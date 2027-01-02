pub mod uploads;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use shared_kernel::http::{ErrorBody, error_response};
use shared_kernel::storage::{StagedUploads, UploadPurpose};
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};
use sqlx::PgPool;
use tokio::sync::Mutex;
use utoipa::ToSchema;
use utoipa_scalar::{Scalar, Servable};

use crate::adapters::{
    AuditPaymentAccountChanges, AuditStockChanges, AuditTaxRuleHistory, DashboardCatalogOptions,
    DashboardEvaluationSources, DashboardSavedCards, FarmingFieldDirectory,
    FarmingGrainMerchantTickets, FarmingPlantingDirectory, FinanceClosedMonths,
    FinanceCostDirectory, FinanceExpensePaymentDirectory, FinanceGrainDebtDirectory,
    FinanceHarvestClosingDirectory, FinancePayDirectory, FinancePayrollDirectory,
    FinancePlantingExpenses, FinanceSalaryDirectory, FinanceTicketLinkDirectory, FinanceUndoGuard,
    FiscalNoteDirectory, FiscalNoteReader, FiscalNoteSupplies, InventoryFinanceClosedHarvests,
    InventoryHarvestCatalog, InventoryManualExits, InventoryProductCatalog,
    InventoryStockDirectory, PartyAssistantCompanyDirectory, PartyAuthActorDirectory,
    PartyCompanyDirectory, PartyCompanyLinkDirectory, PartyEmployeeHistory, PartyMemberDirectory,
    PartyMembershipDirectory, PartyOwnerCount, PartyOwnerDirectory, PartyPartnerDirectory,
    PartyUserDirectory, PayrollCostCenterDirectory, ProcurementPurchaseRequestDirectory,
    StaffEmployeeDirectory, StaffPayrollEmployeeDirectory, StaffSalaryLaunchDirectory,
    TasksTaskDirectory, WeighingCoveredTickets, WeighingTicketDirectory, WeighingTicketUndo,
    connections_apart, fiscal_ports_with, partner_purge_guard, printable_forms_ports,
};
use crate::config::{Config, Environment, MediaConfig};
use crate::gateways::Gateways;
use crate::gateways::staged_uploads::PgStagedUploads;
use crate::middleware;
use crate::middleware::company_kind;

const HEALTH_KEPT_FOR: Duration = Duration::from_secs(1);

/// The last answer of the database, with its time, shared by every call to `GET /health`.
#[derive(Clone)]
pub struct HealthCheck {
    pool: PgPool,
    last: Arc<Mutex<Option<(Instant, bool)>>>,
}

impl HealthCheck {
    fn new(pool: PgPool) -> Self {
        Self {
            pool,
            last: Arc::default(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct HealthBody {
    data: HealthData,
}

#[derive(Serialize, ToSchema)]
pub struct HealthData {
    #[schema(example = "ok")]
    status: String,
}

#[utoipa::path(
    get,
    path = "/health",
    operation_id = "app_health_get",
    tag = "app",
    responses(
        (status = 200, description = "The API and its database answer", body = HealthBody),
        (status = 500, description = "The database does not answer", body = ErrorBody),
    )
)]
pub async fn health(State(check): State<HealthCheck>) -> Result<Json<HealthBody>, UseCaseError> {
    let mut last = check.last.lock().await;
    match *last {
        Some((at, true)) if at.elapsed() < HEALTH_KEPT_FOR => {}
        Some((at, false)) if at.elapsed() < HEALTH_KEPT_FOR => {
            return Err(RepositoryError::Unexpected("the database did not answer".into()).into());
        }
        _ => {
            let answer = sqlx::query("SELECT 1").execute(&check.pool).await;
            *last = Some((Instant::now(), answer.is_ok()));
            answer.map_err(RepositoryError::from)?;
        }
    }

    Ok(Json(HealthBody {
        data: HealthData {
            status: "ok".to_string(),
        },
    }))
}

#[derive(Clone, Serialize, ToSchema)]
pub struct PermissionsBody {
    #[schema(example = json!(["partner:read", "integration_key:create"]))]
    data: Vec<String>,
    #[schema(example = json!({ "camera:watch": ["camera:read"] }))]
    implied: BTreeMap<String, Vec<String>>,
    #[schema(example = json!(["camera:create", "camera:read"]))]
    not_configured: Vec<String>,
}

pub(crate) fn permissions_body(catalog: &[&str], media_configured: bool) -> PermissionsBody {
    let served = |code: &str| catalog.contains(&code);
    let implied = shared_kernel::value_objects::IMPLIED_PERMISSIONS
        .iter()
        .filter(|(implier, implied)| served(implier) && implied.iter().all(|code| served(code)))
        .map(|(implier, implied)| {
            (
                implier.to_string(),
                implied.iter().map(|code| code.to_string()).collect(),
            )
        })
        .collect();
    let not_configured = if media_configured {
        Vec::new()
    } else {
        catalog
            .iter()
            .filter(|code| monitoring::PERMISSIONS.contains(code))
            .map(|code| code.to_string())
            .collect()
    };
    PermissionsBody {
        data: catalog.iter().map(|code| code.to_string()).collect(),
        implied,
        not_configured,
    }
}

#[utoipa::path(
    get,
    path = "/permissions",
    operation_id = "app_permission_list",
    tag = "app",
    security(("session" = [])),
    responses(
        (status = 200, description = "The permission catalog: every permission of every module, which members and integration keys can be given; `implied` maps each code to the codes it implies, and `not_configured` lists the codes whose external service is not configured yet", body = PermissionsBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn permissions(
    State(body): State<Arc<PermissionsBody>>,
    caller: Caller,
) -> Result<Json<PermissionsBody>, UseCaseError> {
    caller.require_user()?;
    Ok(Json(body.as_ref().clone()))
}

#[derive(Serialize, ToSchema)]
pub struct AssistantEmployeesBody {
    data: Vec<AssistantEmployee>,
    /// The names of the company's other partners that hold the full name of one in `data`, so a
    /// homonym is not taken for the employee
    namesakes: Vec<String>,
    /// The company's payroll titles (an employee's pay or a payroll category) and their
    /// settlements, removed ones included (#111, AC-8c)
    payroll_record_ids: Vec<uuid::Uuid>,
    /// The company's payroll categories, removed ones included (#111, AC-8c)
    payroll_category_ids: Vec<uuid::Uuid>,
    /// Whether a payroll title is among `payroll_record_ids` (#111, AC-8c)
    has_payroll_titles: bool,
}

#[derive(Serialize, ToSchema)]
pub struct AssistantEmployee {
    id: uuid::Uuid,
    name: String,
    /// The partner's CPF/CNPJ, digits only; `null` when the partner has none.
    #[schema(required = true)]
    document: Option<String>,
}

#[utoipa::path(
    get,
    path = "/assistant/employees",
    operation_id = "app_assistant_employee_list",
    tag = "app",
    security(("integration_key" = [])),
    responses(
        (status = 200, description = "The MCP server's internal list of the connection's company's partners who are or ever were employees, removed ones included, with the ids of the company's payroll titles, their settlements and its payroll categories; only for an assistant token with the MCP secret, and mounted only when the assistant is on", body = AssistantEmployeesBody),
        (status = 401, description = "Not authenticated (`unauthenticated`)", body = ErrorBody),
        (status = 404, description = "Not an assistant caller, or the assistant is off (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn assistant_employees(
    State(pool): State<PgPool>,
    actor: Actor,
) -> Result<Json<AssistantEmployeesBody>, UseCaseError> {
    if actor.caller().assistant_connection_id().is_none() {
        return Err(UseCaseError::NotFound("route"));
    }
    let company_id = actor.company_id();
    let employees = middleware::employee_partner_ids(&pool, company_id).await?;
    let ids: Vec<uuid::Uuid> = employees.iter().map(|partner| partner.id).collect();
    let removed_documents = party::find_removed_employee_documents(&pool, company_id, &ids).await?;
    Ok(Json(AssistantEmployeesBody {
        namesakes: party::find_partner_namesakes(&pool, company_id, &ids).await?,
        data: employees
            .into_iter()
            .chain(removed_documents)
            .map(|partner| AssistantEmployee {
                id: partner.id,
                name: partner.name,
                document: partner.document,
            })
            .collect(),
        payroll_record_ids: finance::find_payroll_record_ids(&pool, company_id).await?,
        payroll_category_ids: finance::find_payroll_category_ids(&pool, company_id).await?,
        has_payroll_titles: finance::has_payroll_titles(&pool, company_id).await?,
    }))
}

#[derive(Serialize, ToSchema)]
pub struct AssistantCompaniesBody {
    data: Vec<AssistantCompanyEntry>,
}

#[derive(Serialize, ToSchema)]
pub struct AssistantCompanyEntry {
    id: uuid::Uuid,
    name: String,
    #[schema(example = "farm")]
    kind: String,
    #[schema(example = "read")]
    scope: String,
    owner: bool,
}

#[utoipa::path(
    get,
    path = "/assistant/companies",
    operation_id = "app_assistant_company_list",
    tag = "app",
    security(("integration_key" = [])),
    responses(
        (status = 200, description = "The MCP server's internal list of the connection's active companies, in the connection's order, with each one's consented scope (`read`, `partners_titles`, `full`) and the member's owner flag there; only those that still have the member and the assistant enabled. The one route an assistant token reaches without `X-Company-Id` (the header is ignored); not counted in the assistant's member and company limits but in its own budget of 60 per minute per connection; only for an assistant token with the MCP secret, and mounted only when the assistant is on", body = AssistantCompaniesBody),
        (status = 401, description = "Not authenticated (`unauthenticated`)", body = ErrorBody),
        (status = 404, description = "Not an assistant caller, or the assistant is off (`not_found`)", body = ErrorBody),
        (status = 429, description = "More than 60 lists a minute for this connection (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn assistant_companies(
    State(pool): State<PgPool>,
    connection: Option<axum::Extension<middleware::ConnectionCompanies>>,
) -> Result<Json<AssistantCompaniesBody>, UseCaseError> {
    let Some(axum::Extension(connection)) = connection else {
        return Err(UseCaseError::NotFound("route"));
    };
    let ids: Vec<uuid::Uuid> = connection.companies.iter().map(|(id, _)| *id).collect();
    let enabled = party::find_assistant_companies(&pool, connection.user_id).await?;
    let kinds = party::find_companies(&pool, &ids).await?;
    Ok(Json(AssistantCompaniesBody {
        data: connection
            .companies
            .into_iter()
            .filter_map(|(id, scope)| {
                let company = enabled
                    .iter()
                    .find(|company| company.company_id == id && company.assistant_enabled)?;
                let kind = kinds.iter().find(|company| company.id == id)?.kind;
                Some(AssistantCompanyEntry {
                    id,
                    name: company.name.clone(),
                    kind: kind.as_str().to_string(),
                    scope,
                    owner: company.owner,
                })
            })
            .collect(),
    }))
}

const ASSISTANT_COMPANIES_PATH: &str = "/assistant/companies";

pub(crate) async fn not_found() -> Response {
    error_response(
        StatusCode::NOT_FOUND,
        "route_not_found",
        "Endereço não encontrado.",
    )
}

async fn method_not_allowed() -> Response {
    error_response(
        StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
        "Método não permitido.",
    )
}

pub(crate) fn permission_catalog(cameras_enabled: bool) -> Arc<[&'static str]> {
    let cameras: &[&'static str] = if cameras_enabled {
        monitoring::PERMISSIONS
    } else {
        &[]
    };
    party::PERMISSIONS
        .iter()
        .chain(auth::PERMISSIONS)
        .chain(notification::PERMISSIONS)
        .chain(audit::PERMISSIONS)
        .chain(inventory::PERMISSIONS)
        .chain(weighing::PERMISSIONS)
        .chain(finance::PERMISSIONS)
        .chain(fiscal::PERMISSIONS)
        .chain(tasks::PERMISSIONS)
        .chain(staff::PERMISSIONS)
        .chain(procurement::PERMISSIONS)
        .chain(drying::PERMISSIONS)
        .chain(farming::PERMISSIONS)
        .chain(payroll::PERMISSIONS)
        .chain(data_export::PERMISSIONS)
        .chain(printable_forms::PERMISSIONS)
        .chain(dashboard::PERMISSIONS)
        .chain(cameras)
        .copied()
        .collect()
}

fn api_routes(
    pool: PgPool,
    config: &Config,
    gateways: &Gateways,
) -> Result<Router, crate::BoxError> {
    let catalog = permission_catalog(config.cameras_enabled);
    let users = Arc::new(PartyUserDirectory::new(pool.clone()));
    let actors = Arc::new(PartyAuthActorDirectory::new(pool.clone()));
    let partners = Arc::new(PartyPartnerDirectory::new(pool.clone()));
    let memberships = Arc::new(PartyMembershipDirectory::new(pool.clone()));
    let products = Arc::new(InventoryProductCatalog::new(pool.clone()));
    let harvests = Arc::new(InventoryHarvestCatalog::new(pool.clone()));
    let closed_months = Arc::new(FinanceClosedMonths::new(pool.clone()));
    let closed_months_of_writes = Arc::new(FinanceClosedMonths::apart(&pool));
    let apart = connections_apart(&pool);
    let note_reader = Arc::new(FiscalNoteReader::new(&pool, gateways.file_storage.clone()));
    let note_supplies = Arc::new(FiscalNoteSupplies::new(&pool));
    let closed_harvests = Arc::new(InventoryFinanceClosedHarvests::new(pool.clone()));
    let grain_debt_finance = Arc::new(FinanceGrainDebtDirectory::new(pool.clone()));
    let linked_undo =
        weighing::LinkedUndo::new(Arc::new(FinanceTicketLinkDirectory::new(pool.clone())));

    let staged_uploads = PgStagedUploads::new(pool.clone(), gateways.file_storage.clone());
    let staged: Arc<dyn StagedUploads> = Arc::new(staged_uploads.clone());
    let mut prechecks: uploads::UploadPrechecks = finance::upload_prechecks(
        pool.clone(),
        partners.clone(),
        products.clone(),
        harvests.clone(),
        Arc::new(WeighingTicketDirectory::new(pool.clone())),
        Arc::new(InventoryStockDirectory::new(pool.clone())),
        Arc::new(PartyMemberDirectory::new(pool.clone())),
        Arc::new(FarmingPlantingDirectory::new(pool.clone())),
        Arc::new(ProcurementPurchaseRequestDirectory::new(pool.clone())),
        gateways.file_storage.clone(),
        Arc::new(FiscalNoteDirectory::new(pool.clone())),
        fiscal::signature_anchors()?,
    )
    .into_iter()
    .collect();
    prechecks.insert(
        UploadPurpose::PayrollRunDocument,
        Arc::new(payroll::run_document_precheck(pool.clone())),
    );
    prechecks.insert(
        UploadPurpose::TasksTaskFile,
        Arc::new(tasks::task_file_precheck(
            pool.clone(),
            Arc::new(PartyMemberDirectory::new(pool.clone())),
            Arc::new(StaffEmployeeDirectory::new(pool.clone())),
        )),
    );
    prechecks.insert(
        UploadPurpose::TasksObservationAttachment,
        Arc::new(tasks::observation_attachment_precheck(pool.clone())),
    );

    prechecks.insert(
        UploadPurpose::ProcurementQuoteFile,
        Arc::new(procurement::quote_file_precheck(
            pool.clone(),
            memberships.clone(),
            Arc::new(TasksTaskDirectory::new(pool.clone())),
        )),
    );

    let routes = Router::new()
        .route("/permissions", get(permissions))
        .with_state(Arc::new(permissions_body(
            &catalog,
            config.cameras().is_some(),
        )))
        .merge(company_kind::serving(
            party::router(
                pool.clone(),
                catalog.clone(),
                partner_purge_guard(&apart),
                Arc::new(AuditPaymentAccountChanges::new(pool.clone())),
                Arc::new(PartyEmployeeHistory::new(pool.clone())),
                Arc::new(FiscalNoteDirectory::new(pool.clone())),
            ),
            party::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            auth::router(pool.clone(), catalog, config.auth.clone(), users),
            auth::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            audit::router(
                pool.clone(),
                actors,
                Arc::new(FinancePayDirectory::new(pool.clone())),
            ),
            audit::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            inventory::router(
                pool.clone(),
                partners.clone(),
                memberships.clone(),
                Arc::new(PartyCompanyDirectory::new(pool.clone())),
                Arc::new(FinanceHarvestClosingDirectory::new(pool.clone())),
                Arc::new(WeighingCoveredTickets),
                Arc::new(FinanceUndoGuard::new(pool.clone())),
                closed_months_of_writes.clone(),
                config.inventory_batch,
                inventory::GrainDebtDirectories {
                    shareholders: grain_debt_finance.clone(),
                    sales: grain_debt_finance.clone(),
                    users: Arc::new(PartyMemberDirectory::new(pool.clone())),
                    board_prices: grain_debt_finance.clone(),
                },
                Arc::new(AuditStockChanges::new(pool.clone())),
                Arc::new(WeighingTicketUndo(linked_undo.clone())),
            ),
            inventory::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            inventory::grain_merchant_balances_router(
                pool.clone(),
                memberships.clone(),
                Arc::new(PartyCompanyLinkDirectory::new(pool.clone())),
                Arc::new(WeighingTicketDirectory::new(pool.clone())),
            ),
            inventory::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            inventory::residue_settings_router(pool.clone()).merge(inventory::old_exits_router(
                pool.clone(),
                inventory::OldExitDirectories {
                    partners: partners.clone(),
                    tickets: Arc::new(WeighingTicketDirectory::new(pool.clone())),
                    sales: grain_debt_finance,
                    harvest_closings: Arc::new(FinanceHarvestClosingDirectory::new(pool.clone())),
                    closed_months: closed_months.clone(),
                },
            )),
            inventory::RESIDUE_SETTINGS_COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            weighing::router(
                pool.clone(),
                partners.clone(),
                products.clone(),
                harvests.clone(),
                memberships.clone(),
                config.awaiting_alert_mode,
                gateways.scale_program.clone(),
                closed_harvests.clone(),
                Arc::new(InventoryManualExits::new(pool.clone())),
                closed_months.clone(),
                note_supplies.clone(),
                linked_undo.clone(),
            ),
            weighing::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            weighing::manual_ticket_router(
                pool.clone(),
                partners.clone(),
                products.clone(),
                harvests.clone(),
                memberships.clone(),
                closed_harvests,
                closed_months,
                note_supplies,
            ),
            weighing::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            weighing::ticket_links_router(pool.clone(), linked_undo),
            weighing::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            finance::with_staged_uploads(
                finance::with_month_key(
                    finance::with_salary_launches(
                        finance::with_owner_directory(
                            finance::with_fiscal_notes(
                                finance::router(
                                    pool.clone(),
                                    partners.clone(),
                                    products.clone(),
                                    harvests.clone(),
                                    Arc::new(WeighingTicketDirectory::new(pool.clone())),
                                    Arc::new(InventoryStockDirectory::new(pool.clone())),
                                    Arc::new(PartyMemberDirectory::new(pool.clone())),
                                    Arc::new(FarmingPlantingDirectory::new(pool.clone())),
                                    Arc::new(ProcurementPurchaseRequestDirectory::new(
                                        pool.clone(),
                                    )),
                                    gateways.file_storage.clone(),
                                ),
                                Arc::new(FiscalNoteDirectory::new(pool.clone())),
                                note_reader.clone(),
                            ),
                            Arc::new(PartyOwnerDirectory::new(pool.clone())),
                        ),
                        Arc::new(StaffSalaryLaunchDirectory::new(pool.clone())),
                    ),
                    config.not_charged_preview_key.clone(),
                ),
                staged.clone(),
            ),
            finance::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            finance::not_charged_router(
                pool.clone(),
                partners.clone(),
                products.clone(),
                harvests.clone(),
                Arc::new(WeighingTicketDirectory::new(pool.clone())),
                Arc::new(InventoryStockDirectory::new(pool.clone())),
                Arc::new(PartyMemberDirectory::new(pool.clone())),
                Arc::new(FarmingPlantingDirectory::new(pool.clone())),
                Arc::new(ProcurementPurchaseRequestDirectory::new(pool.clone())),
                gateways.file_storage.clone(),
                config.not_charged_preview_key.clone(),
            ),
            finance::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            finance::with_staged_uploads(
                finance::documents_router(
                    pool.clone(),
                    partners.clone(),
                    products.clone(),
                    harvests.clone(),
                    Arc::new(WeighingTicketDirectory::new(pool.clone())),
                    Arc::new(InventoryStockDirectory::new(pool.clone())),
                    Arc::new(PartyMemberDirectory::new(pool.clone())),
                    Arc::new(FarmingPlantingDirectory::new(pool.clone())),
                    Arc::new(ProcurementPurchaseRequestDirectory::new(pool.clone())),
                    gateways.file_storage.clone(),
                    Arc::new(FiscalNoteDirectory::new(pool.clone())),
                    fiscal::signature_anchors()?,
                ),
                staged.clone(),
            ),
            finance::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            finance::fiscal_note_titles_router(
                pool.clone(),
                partners.clone(),
                products.clone(),
                harvests.clone(),
                Arc::new(WeighingTicketDirectory::new(pool.clone())),
                Arc::new(InventoryStockDirectory::new(pool.clone())),
                Arc::new(PartyMemberDirectory::new(pool.clone())),
                Arc::new(FarmingPlantingDirectory::new(pool.clone())),
                Arc::new(ProcurementPurchaseRequestDirectory::new(pool.clone())),
                note_reader,
            ),
            finance::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            finance::card_preview_router(
                pool.clone(),
                Arc::new(DashboardSavedCards::new(pool.clone())),
            ),
            finance::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            finance::sharing_router(
                pool.clone(),
                Arc::new(PartyOwnerDirectory::new(pool.clone())),
            ),
            finance::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            finance::intercompany_not_charged_router(
                pool.clone(),
                Arc::new(PartyOwnerDirectory::new(pool.clone())),
                config.not_charged_preview_key.clone(),
            ),
            finance::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            finance::statements_router(
                pool.clone(),
                partners.clone(),
                Arc::new(PartyMemberDirectory::new(pool.clone())),
                Arc::new(PartyOwnerCount::new(pool.clone())),
                Arc::new(FarmingPlantingDirectory::new(pool.clone())),
            ),
            finance::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            finance::attach_targets_router(
                pool.clone(),
                partners.clone(),
                config
                    .assistant
                    .as_ref()
                    .map(|settings| settings.app_url.clone())
                    .or_else(|| config.notification.app_url.clone()),
            ),
            finance::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            tasks::router(
                pool.clone(),
                gateways.file_storage.clone(),
                Arc::new(PartyMemberDirectory::new(pool.clone())),
                Arc::new(StaffEmployeeDirectory::new(pool.clone())),
                staged.clone(),
            ),
            tasks::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            staff::router_with_finance(
                pool.clone(),
                partners.clone(),
                memberships.clone(),
                Arc::new(PartyCompanyDirectory::new(pool.clone())),
                Arc::new(FinanceSalaryDirectory::new(pool.clone())),
                Arc::new(PayrollCostCenterDirectory::new(pool.clone())),
                gateways.time_clock_limits.clone(),
            ),
            staff::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            procurement::router(
                pool.clone(),
                products.clone(),
                memberships.clone(),
                Arc::new(TasksTaskDirectory::new(pool.clone())),
                Arc::new(FinanceExpensePaymentDirectory::new(pool.clone())),
                gateways.file_storage.clone(),
                staged.clone(),
            ),
            procurement::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            drying::router(
                pool.clone(),
                Arc::new(FinanceCostDirectory::new(pool.clone())),
                Arc::new(WeighingTicketDirectory::new(pool.clone())),
                products.clone(),
                memberships.clone(),
            ),
            drying::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            farming::router(
                pool.clone(),
                farming::Ports {
                    harvests: harvests.clone(),
                    finance: Arc::new(FinancePlantingExpenses::new(pool.clone())),
                    products: Arc::new(InventoryProductCatalog::new(pool.clone())),
                    stock: Arc::new(InventoryStockDirectory::new(pool.clone())),
                    partners: partners.clone(),
                    tickets: Arc::new(FarmingGrainMerchantTickets::new(pool.clone())),
                },
            ),
            farming::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            payroll::router_with_uploads(
                pool.clone(),
                payroll::Ports {
                    companies: Arc::new(PartyCompanyDirectory::new(pool.clone())),
                    employees: Arc::new(StaffPayrollEmployeeDirectory::new(pool.clone())),
                    partners: partners.clone(),
                    fields: Arc::new(FarmingFieldDirectory::new(pool.clone())),
                    finance: Arc::new(FinancePayrollDirectory::new(pool.clone())),
                    storage: gateways.file_storage.clone(),
                    closed_months: closed_months_of_writes,
                },
                staged.clone(),
            ),
            payroll::COMPANY_KINDS,
        ))
        .merge(uploads::router(staged_uploads, prechecks))
        .merge(company_kind::serving(
            middleware::printable_forms::guarded(printable_forms::router(
                pool.clone(),
                printable_forms_ports(&pool, gateways.file_storage.clone()),
                gateways.typesetter.clone(),
            )),
            printable_forms::COMPANY_KINDS,
        ))
        .merge(company_kind::serving(
            dashboard::router(
                pool.clone(),
                Arc::new(DashboardEvaluationSources::new(pool.clone())),
                Arc::new(DashboardCatalogOptions::new(pool.clone())),
            ),
            dashboard::COMPANY_KINDS,
        ))
        .merge(data_export::router(
            pool.clone(),
            gateways.file_storage.clone(),
        ));

    let routes = routes.merge(company_kind::serving(
        finance::with_staged_uploads(
            finance::service_contracts_router(
                pool.clone(),
                partners.clone(),
                products.clone(),
                harvests.clone(),
                Arc::new(WeighingTicketDirectory::new(pool.clone())),
                Arc::new(InventoryStockDirectory::new(pool.clone())),
                Arc::new(PartyMemberDirectory::new(pool.clone())),
                Arc::new(FarmingPlantingDirectory::new(pool.clone())),
                Arc::new(ProcurementPurchaseRequestDirectory::new(pool.clone())),
                gateways.file_storage.clone(),
            ),
            staged.clone(),
        ),
        finance::SERVICE_COMPANY_KINDS,
    ));
    let routes = routes.merge(company_kind::serving(
        finance::shareholder_router(
            pool.clone(),
            partners.clone(),
            products.clone(),
            harvests.clone(),
            Arc::new(WeighingTicketDirectory::new(pool.clone())),
            Arc::new(InventoryStockDirectory::new(pool.clone())),
            Arc::new(PartyMemberDirectory::new(pool.clone())),
            Arc::new(FarmingPlantingDirectory::new(pool.clone())),
            Arc::new(ProcurementPurchaseRequestDirectory::new(pool.clone())),
            gateways.file_storage.clone(),
            Arc::new(PartyOwnerDirectory::new(pool.clone())),
        ),
        finance::SHAREHOLDER_COMPANY_KINDS,
    ));
    let routes = routes.merge(company_kind::serving(
        finance::withholdings_router(
            pool.clone(),
            partners.clone(),
            products.clone(),
            harvests.clone(),
            Arc::new(WeighingTicketDirectory::new(pool.clone())),
            Arc::new(InventoryStockDirectory::new(pool.clone())),
            Arc::new(PartyMemberDirectory::new(pool.clone())),
            Arc::new(FarmingPlantingDirectory::new(pool.clone())),
            Arc::new(ProcurementPurchaseRequestDirectory::new(pool.clone())),
            gateways.file_storage.clone(),
        ),
        finance::WITHHOLDING_COMPANY_KINDS,
    ));

    let routes = match &config.assistant {
        Some(settings) => routes
            .merge(
                Router::new()
                    .route(
                        middleware::ASSISTANT_EMPLOYEES_PATH,
                        get(assistant_employees),
                    )
                    .route(ASSISTANT_COMPANIES_PATH, get(assistant_companies))
                    .with_state(pool.clone()),
            )
            .merge(auth::assistant_router(
                pool.clone(),
                settings.clone(),
                Arc::new(PartyAssistantCompanyDirectory::new(pool.clone())),
                gateways.client_metadata.clone(),
            )?),
        None => routes,
    };

    let routes = match (config.cameras(), &gateways.media_server) {
        (Some(media), Some(media_server)) => routes.merge(company_kind::serving(
            monitoring::router(pool.clone(), media.settings.clone(), media_server.clone()),
            monitoring::COMPANY_KINDS,
        )),
        _ => routes,
    };

    Ok(match &gateways.fiscal {
        Some(fiscal_gateways) => {
            let ports = fiscal_ports_with(&pool, apart);
            routes
                .merge(company_kind::serving(
                    fiscal::router_with_history(
                        pool.clone(),
                        ports.clone(),
                        fiscal_gateways.clone(),
                        gateways.file_storage.clone(),
                        config.fiscal_retention_purge_enabled,
                        Arc::new(AuditTaxRuleHistory::new(pool.clone())),
                    ),
                    fiscal::COMPANY_KINDS,
                ))
                .merge(company_kind::serving(
                    fiscal::invoice_tickets_router(pool.clone(), ports.clone()),
                    fiscal::INVOICE_TICKET_COMPANY_KINDS,
                ))
                .merge(company_kind::serving(
                    fiscal::purchase_draft_router(
                        pool.clone(),
                        ports,
                        fiscal_gateways.clone(),
                        gateways.file_storage.clone(),
                    ),
                    fiscal::PURCHASE_DRAFT_COMPANY_KINDS,
                ))
        }
        None => routes,
    })
}

fn api(routes: Router, config: &Config, pool: &PgPool) -> Router {
    middleware::apply(
        routes
            .fallback(not_found)
            .method_not_allowed_fallback(method_not_allowed),
        config,
        pool,
    )
}

pub fn build(
    pool: PgPool,
    config: &Config,
    gateways: &Gateways,
    spec: utoipa::openapi::OpenApi,
) -> Result<Router, crate::BoxError> {
    let api = api(api_routes(pool.clone(), config, gateways)?, config, &pool);
    let router = Router::new()
        .route("/health", get(health))
        .with_state(HealthCheck::new(pool));

    let router = match config.environment {
        Environment::Development => {
            let document = Json(spec.clone());
            router
                .route(
                    "/openapi.json",
                    get(move || {
                        let document = document.clone();
                        async move { document }
                    }),
                )
                .merge(Scalar::with_url("/docs", spec))
        }
        Environment::Production => router,
    };

    Ok(middleware::secure_responses(
        router
            .method_not_allowed_fallback(method_not_allowed)
            .merge(api),
        config.environment,
    ))
}

pub fn build_internal(pool: PgPool, media: &MediaConfig) -> Result<Router, crate::BoxError> {
    let alert = media
        .alert_url
        .as_deref()
        .map(crate::gateways::MediaAlert::new)
        .transpose()?;
    Ok(middleware::apply_internal(
        monitoring::internal_router(pool.clone(), media.settings.clone()),
        &pool,
        media,
        alert,
    ))
}

#[cfg(test)]
mod tests {
    mod accepted_before_the_close;
    mod cameras_wiring;
    mod dashboard_wiring;
    mod document_answers;
    mod documents_app_integration;
    mod documents_in_parts;
    mod e2e_nfe_approval;
    mod farm_balance_at_grain_merchant;
    mod farm_exits_at_grain_merchant;
    mod fix_invoice_detail_matching;
    mod future_delivery;
    mod int84_flags;
    mod linked_ticket_permission;
    mod login_device;
    mod note_input_purchase_draft;
    mod note_input_purchase_link;
    mod note_purchase_draft;
    mod note_purchase_link;
    mod note_recipients;
    mod note_tickets;
    mod observation_files_in_parts;
    mod old_exits;
    mod partner_incomplete;
    mod partner_purge_blocks;
    mod printable_forms_qa;
    mod printable_forms_wiring;
    mod purchase_from_note;
    mod qa_74_s1_salary_guard;
    mod qa_74_s2_staff;
    mod qa_74_s3_join;
    mod qa_78_s1a;
    mod qa_78_s1b;
    mod qa_85_s1a;
    mod qa_documents_app;
    mod qa_fix_invoice_detail;
    mod qa_partner_incomplete;
    mod qa_s1i_statements;
    mod qa_s2_small_upload;
    mod salary_visibility;
    mod service_contracts_served;
    mod tasks_purchase_requests;
    mod time_clock_invitation;
    mod titles_from_notes;
    mod two_at_once;

    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderValue, Request, StatusCode};
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;
    use crate::config::ClientIpHeader;
    use crate::openapi;

    mod qa_payroll_pa1;
    mod qa_s5;

    fn closed_months(pool: &sqlx::PgPool) -> Arc<dyn weighing::ClosedMonths> {
        Arc::new(FinanceClosedMonths::new(pool.clone()))
    }

    fn note_supplies(pool: &sqlx::PgPool) -> Arc<dyn weighing::NoteSupplies> {
        Arc::new(FiscalNoteSupplies::new(pool))
    }

    fn config(environment: Environment) -> Config {
        Config {
            assistant: None,
            database_url: String::new(),
            database_max_connections: 20,
            bind_address: "127.0.0.1:0".parse().unwrap(),
            environment,
            allowed_origins: vec![HeaderValue::from_static("https://app.example.com")],
            client_ip_header: ClientIpHeader::XForwardedFor,
            trusted_proxy_hops: 1,
            cloudflare_ranges: Vec::new(),
            auth: auth::Settings {
                code_secret: auth::CodeSecret::new(&[7; 32]).unwrap(),
                log_codes: false,
            },
            not_charged_preview_key: finance::NotChargedPreviewKey::new(&[9; 32]).unwrap(),
            notification: notification::Settings {
                app_name: "Safra".to_string(),
                app_url: None,
            },
            awaiting_alert_mode: weighing::AwaitingAlertMode::Hourly,
            messaging: crate::config::Messaging::Log,
            certificate_key: [7; 32],
            technical_supplier: fiscal::TechnicalSupplier::default(),
            file_storage: crate::config::FileStorageSettings::Local,
            scale_app_download_base_url: None,
            fiscal_retention_purge_enabled: false,
            inventory_batch: inventory::BatchLimits::default(),
            cameras_enabled: false,
            media: None,
            typeset_concurrency: shared_kernel::typeset::DEFAULT_CONCURRENCY,
        }
    }

    fn gateways() -> Gateways {
        Gateways {
            file_storage: Arc::new(crate::gateways::ScratchStorage::new("router")),
            fiscal: None,
            client_metadata: Arc::new(ClaudeMetadata),
            scale_program: Arc::new(crate::gateways::UnconfiguredScaleProgramHost),
            media_server: None,
            typesetter: shared_kernel::typeset::Typesetter::new(
                shared_kernel::typeset::DEFAULT_CONCURRENCY,
            )
            .unwrap(),
            time_clock_limits: Arc::new(crate::adapters::time_clock_limits::TimeClockLimits::new()),
        }
    }

    struct ClaudeMetadata;

    #[async_trait::async_trait]
    impl auth::ClientMetadataGateway for ClaudeMetadata {
        async fn fetch(&self, client_id: &str) -> Result<auth::ClientMetadata, UseCaseError> {
            Ok(auth::ClientMetadata {
                client_id: client_id.to_string(),
                client_name: Some("Claude".to_string()),
                redirect_uris: vec!["https://claude.ai/api/mcp/auth_callback".to_string()],
                token_endpoint_auth_method: Some("none".to_string()),
            })
        }
    }

    async fn get_path(router: Router, path: &str) -> Response {
        router
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    async fn body_of(response: Response) -> Value {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[sqlx::test]
    async fn health_answers_200_when_the_database_answers(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        let response = get_path(router, "/health").await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            body_of(response).await,
            json!({ "data": { "status": "ok" } })
        );
    }

    #[sqlx::test]
    async fn health_sits_outside_the_middleware(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        let response = get_path(router, "/health").await;

        assert!(!response.headers().contains_key("x-request-id"));
    }

    #[sqlx::test]
    async fn every_response_carries_nosniff_no_store_and_in_production_hsts(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        for path in ["/health", "/permissions", "/nothing/here"] {
            let response = get_path(router.clone(), path).await;

            let headers = response.headers();
            assert_eq!(headers["x-content-type-options"], "nosniff", "{path}");
            assert_eq!(headers["cache-control"], "no-store", "{path}");
            assert_eq!(
                headers["strict-transport-security"], "max-age=63072000; includeSubDomains",
                "{path}"
            );
        }
    }

    #[sqlx::test]
    async fn a_panicking_route_answers_the_internal_error_with_the_security_headers(pool: PgPool) {
        // `build`'s own composition (`api` inside `secure_responses`), with a route that panics.
        let config = config(Environment::Production);
        let routes = Router::new().route(
            "/panics",
            get(|| async {
                let rows: Vec<u8> = Vec::new();
                rows[3].to_string()
            }),
        );
        let router = middleware::secure_responses(api(routes, &config, &pool), config.environment);

        let response = get_path(router, "/panics").await;

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let headers = response.headers().clone();
        assert_eq!(headers["x-content-type-options"], "nosniff");
        assert_eq!(headers["cache-control"], "no-store");
        assert_eq!(
            headers["strict-transport-security"],
            "max-age=63072000; includeSubDomains"
        );
        assert!(headers.contains_key("x-request-id"));
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "internal", "message": "Erro interno. Tente novamente." } })
        );
    }

    #[sqlx::test]
    async fn development_answers_without_hsts(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Development),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        let response = get_path(router, "/permissions").await;

        assert_eq!(response.headers()["x-content-type-options"], "nosniff");
        assert_eq!(response.headers()["cache-control"], "no-store");
        assert!(!response.headers().contains_key("strict-transport-security"));
    }

    #[sqlx::test]
    async fn health_answers_500_when_the_database_does_not_answer(pool: PgPool) {
        let router = build(
            pool.clone(),
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();
        pool.close().await;

        let response = get_path(router, "/health").await;

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "internal", "message": "Erro interno. Tente novamente." } })
        );
    }

    #[sqlx::test]
    async fn health_repeats_its_last_answer_for_one_second(pool: PgPool) {
        let check = HealthCheck::new(pool.clone());
        let ask = || health(State(check.clone()));

        *check.last.lock().await = Some((Instant::now(), false));
        assert!(ask().await.is_err());
        *check.last.lock().await = Some((Instant::now() - HEALTH_KEPT_FOR, false));
        assert!(ask().await.is_ok());
        pool.close().await;
        assert!(ask().await.is_ok());
        *check.last.lock().await = Some((Instant::now() - HEALTH_KEPT_FOR, true));
        assert!(ask().await.is_err());
    }

    #[sqlx::test]
    async fn an_unknown_route_goes_through_the_middleware(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        let response = get_path(router, "/nothing-here").await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(response.headers().contains_key("x-request-id"));
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "route_not_found", "message": "Endereço não encontrado." } })
        );
    }

    #[sqlx::test]
    async fn the_health_response_is_json(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        let response = get_path(router, "/health").await;

        assert_eq!(response.headers()["content-type"], "application/json");
    }

    #[sqlx::test]
    async fn health_needs_no_credentials_and_ignores_cookies_and_origins(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        let response = router
            .oneshot(
                Request::get("/health")
                    .header("cookie", "session=invalid")
                    .header("origin", "https://evil.example.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            !response
                .headers()
                .contains_key("access-control-allow-origin")
        );
    }

    #[sqlx::test]
    async fn unknown_routes_under_auth_are_rate_limited_before_they_are_not_found(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();
        let request = || {
            Request::post("/auth/login")
                .header("x-forwarded-for", "203.0.113.7")
                .body(Body::empty())
                .unwrap()
        };
        for _ in 0..20 {
            let response = router.clone().oneshot(request()).await.unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        }

        let response = router.oneshot(request()).await.unwrap();

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            body_of(response).await["error"]["code"],
            "too_many_requests"
        );
    }

    #[sqlx::test]
    async fn asking_for_a_contact_change_shares_the_rate_limit_budget_of_the_auth_routes(
        pool: PgPool,
    ) {
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();
        let request = |path: &str| {
            Request::post(path)
                .header("x-forwarded-for", "203.0.113.8")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "email": "nova@example.com" }).to_string(),
                ))
                .unwrap()
        };
        for index in 0..20 {
            let path = if index % 2 == 0 {
                "/me/contact-changes"
            } else {
                "/auth/login"
            };
            let response = router.clone().oneshot(request(path)).await.unwrap();
            assert_ne!(response.status(), StatusCode::TOO_MANY_REQUESTS, "{path}");
        }

        let response = router
            .oneshot(request("/me/contact-changes"))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            body_of(response).await["error"]["code"],
            "too_many_requests"
        );
    }

    #[sqlx::test]
    async fn development_serves_the_spec_and_the_reference(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Development),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        let spec = get_path(router.clone(), "/openapi.json").await;
        let docs = get_path(router, "/docs").await;

        assert_eq!(spec.status(), StatusCode::OK);
        assert!(!spec.headers().contains_key("x-request-id"));
        assert_eq!(body_of(spec).await["info"]["title"], "Management API");
        assert_eq!(docs.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn production_serves_neither_the_spec_nor_the_reference(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        assert_eq!(
            get_path(router.clone(), "/openapi.json").await.status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            get_path(router, "/docs").await.status(),
            StatusCode::NOT_FOUND
        );
    }

    fn method_not_allowed_body() -> Value {
        json!({ "error": { "code": "method_not_allowed", "message": "Método não permitido." } })
    }

    #[sqlx::test]
    async fn a_wrong_method_on_an_api_route_answers_405_with_the_error_body(pool: PgPool) {
        let router = api(
            Router::new().route("/things", get(|| async { "ok" })),
            &config(Environment::Production),
            &pool,
        );

        let response = router
            .oneshot(Request::post("/things").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert!(response.headers().contains_key("x-request-id"));
        assert!(response.headers().contains_key("allow"));
        assert_eq!(body_of(response).await, method_not_allowed_body());
    }

    #[sqlx::test]
    async fn a_wrong_method_on_health_answers_405_with_the_error_body(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        let response = router
            .oneshot(Request::post("/health").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(body_of(response).await, method_not_allowed_body());
    }

    fn sign_up_request(email: &str, phone: &str, document: &str) -> Request<Body> {
        Request::post("/users")
            .header("content-type", "application/json")
            .body(Body::from(
                json!({
                    "name": "Dora",
                    "email": email,
                    "phone": phone,
                    "document": document,
                    "confirmation_channel": "whatsapp"
                })
                .to_string(),
            ))
            .unwrap()
    }

    #[sqlx::test]
    async fn the_sign_up_route_of_party_is_mounted_behind_the_middleware(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let router = build(
            pool.clone(),
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        let response = router
            .oneshot(sign_up_request(
                "dora@example.com",
                "(14) 95555-5555",
                "390.533.447-05",
            ))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CREATED);
        assert!(response.headers().contains_key("x-request-id"));
        let body = body_of(response).await;
        assert_eq!(body["data"]["email"], "dora@example.com");
        assert!(body["data"]["confirmed_at"].is_null());
        let events: Vec<String> =
            sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY event_type")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            events,
            ["ActionPerformed", "RequestHandled", "UserRegistered"]
        );
    }

    #[sqlx::test]
    async fn a_second_sign_up_with_the_same_email_answers_409_through_the_app(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let router = build(
            pool.clone(),
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();
        router
            .clone()
            .oneshot(sign_up_request(
                "dora@example.com",
                "(14) 95555-5555",
                "390.533.447-05",
            ))
            .await
            .unwrap();

        let response = router
            .oneshot(sign_up_request(
                "dora@example.com",
                "(14) 94444-4444",
                "529.982.247-25",
            ))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(body_of(response).await["error"]["code"], "email_in_use");
    }

    #[sqlx::test]
    async fn the_other_party_routes_answer_401_to_an_anonymous_request(pool: PgPool) {
        party::migrate(&pool).await.unwrap();

        for path in ["/me", "/companies", "/company", "/members", "/partners"] {
            let router = build(
                pool.clone(),
                &config(Environment::Production),
                &gateways(),
                openapi::spec(),
            )
            .unwrap();

            let response = get_path(router, path).await;

            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
            assert!(response.headers().contains_key("x-request-id"), "{path}");
            assert_eq!(body_of(response).await["error"]["code"], "unauthenticated");
        }
    }

    #[sqlx::test]
    async fn a_wrong_method_on_a_party_route_answers_405_with_the_error_body(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        let response = router
            .oneshot(Request::delete("/users").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert!(response.headers().contains_key("x-request-id"));
        assert_eq!(body_of(response).await, method_not_allowed_body());
    }

    #[sqlx::test]
    async fn a_malformed_sign_up_body_answers_400_with_the_error_body(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        let response = router
            .oneshot(
                Request::post("/users")
                    .header("content-type", "application/json")
                    .body(Body::from("{\"name\":"))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await["error"]["code"], "bad_request");
    }

    #[test]
    fn the_permission_catalog_holds_every_modules_permissions() {
        let catalog = permission_catalog(true);

        assert_eq!(
            catalog.len(),
            party::PERMISSIONS.len()
                + auth::PERMISSIONS.len()
                + notification::PERMISSIONS.len()
                + audit::PERMISSIONS.len()
                + inventory::PERMISSIONS.len()
                + weighing::PERMISSIONS.len()
                + finance::PERMISSIONS.len()
                + fiscal::PERMISSIONS.len()
                + tasks::PERMISSIONS.len()
                + staff::PERMISSIONS.len()
                + procurement::PERMISSIONS.len()
                + drying::PERMISSIONS.len()
                + farming::PERMISSIONS.len()
                + payroll::PERMISSIONS.len()
                + data_export::PERMISSIONS.len()
                + monitoring::PERMISSIONS.len()
                + printable_forms::PERMISSIONS.len()
                + dashboard::PERMISSIONS.len()
        );
        assert!(catalog.contains(&"member:create"));
        assert!(catalog.contains(&"integration_key:create"));
        assert!(catalog.contains(&"change_record:read"));
        assert!(catalog.contains(&"request_record:read"));
        assert!(catalog.contains(&"stock_balance:read"));
        assert!(catalog.contains(&"ticket:create"));
        assert!(catalog.contains(&"manual_ticket:manage"));
        assert!(catalog.contains(&"sale:update"));
        assert!(catalog.contains(&"price:negotiate"));
        assert!(catalog.contains(&"invoice:create"));
        assert!(catalog.contains(&"payroll:read"));
        assert!(catalog.contains(&"payroll_summary:read"));
        assert!(catalog.contains(&"invoice_import:create"));
        assert!(catalog.contains(&"partner_payment_account:read"));
        assert!(catalog.contains(&"withholding_tax:create"));
        assert!(catalog.contains(&"purchase_approval:create"));
        assert!(catalog.contains(&"drying_shift:create"));
        assert!(catalog.contains(&"field_cost:read"));
        assert!(catalog.contains(&"camera:read"));
        assert!(catalog.contains(&"camera:watch"));
    }

    #[test]
    fn camera_watch_is_a_valid_permission_of_the_catalog() {
        let catalog = permission_catalog(true);

        assert!(shared_kernel::value_objects::Permission::new("camera:watch", &catalog).is_ok());
    }

    #[test]
    fn the_permission_catalog_has_no_duplicates_and_only_valid_permissions() {
        let catalog = permission_catalog(true);

        let unique: std::collections::BTreeSet<&str> = catalog.iter().copied().collect();
        assert_eq!(unique.len(), catalog.len());
        for permission in catalog.iter() {
            assert!(
                shared_kernel::value_objects::Permission::new(permission, &catalog).is_ok(),
                "{permission}"
            );
        }
    }

    #[test]
    fn the_salary_permissions_staff_checks_are_finance_permissions() {
        let catalog = permission_catalog(true);

        assert!(!staff::FINANCE_PERMISSIONS.is_empty());
        for permission in staff::FINANCE_PERMISSIONS {
            assert!(finance::PERMISSIONS.contains(&permission), "{permission}");
            assert!(catalog.contains(&permission), "{permission}");
        }
    }

    #[test]
    fn the_task_permission_procurement_checks_is_a_tasks_permission() {
        assert!(tasks::PERMISSIONS.contains(&"task:read"));
    }

    #[test]
    fn the_record_permissions_printable_forms_checks_are_party_and_finance_permissions() {
        let catalog = permission_catalog(false);

        assert_eq!(
            printable_forms::RECORD_PERMISSIONS,
            ["contract:read", "partner:read"]
        );
        assert!(finance::PERMISSIONS.contains(&"contract:read"));
        assert!(party::PERMISSIONS.contains(&"partner:read"));
        for permission in printable_forms::RECORD_PERMISSIONS {
            assert!(catalog.contains(permission), "{permission}");
        }
    }

    #[test]
    fn the_permission_catalog_lists_the_printable_forms_permissions() {
        let catalog = permission_catalog(false);

        for permission in printable_forms::PERMISSIONS {
            assert!(catalog.contains(permission), "{permission}");
        }
    }

    #[derive(Default)]
    struct SentMessages(std::sync::Mutex<Vec<notification::Message>>);

    #[async_trait::async_trait]
    impl notification::MessageGateway for SentMessages {
        async fn send(
            &self,
            message: &notification::Message,
        ) -> Result<Option<String>, UseCaseError> {
            self.0.lock().unwrap().push(message.clone());
            Ok(None)
        }
    }

    struct Running {
        router: Router,
        pool: PgPool,
        dispatcher: crate::dispatcher::Dispatcher,
        messages: Arc<SentMessages>,
        file_storage: Arc<dyn shared_kernel::storage::FileStorage>,
    }

    impl Running {
        async fn start(pool: PgPool) -> Self {
            Self::start_with(pool, config(Environment::Production)).await
        }

        async fn start_with(pool: PgPool, config: Config) -> Self {
            Self::start_with_gateways(pool, config, gateways()).await
        }

        async fn start_with_gateways(pool: PgPool, config: Config, gateways: Gateways) -> Self {
            party::migrate(&pool).await.unwrap();
            auth::migrate(&pool).await.unwrap();
            notification::migrate(&pool).await.unwrap();
            audit::migrate(&pool).await.unwrap();
            inventory::migrate(&pool).await.unwrap();
            weighing::migrate(&pool).await.unwrap();
            finance::migrate(&pool).await.unwrap();
            fiscal::migrate(&pool).await.unwrap();
            tasks::migrate(&pool).await.unwrap();
            staff::migrate(&pool).await.unwrap();
            procurement::migrate(&pool).await.unwrap();
            drying::migrate(&pool).await.unwrap();
            farming::migrate(&pool).await.unwrap();
            payroll::migrate(&pool).await.unwrap();
            data_export::migrate(&pool).await.unwrap();
            monitoring::migrate(&pool).await.unwrap();
            printable_forms::migrate(&pool).await.unwrap();
            dashboard::migrate(&pool).await.unwrap();
            let messages = Arc::new(SentMessages::default());
            let dispatcher = crate::dispatcher::Dispatcher::new(
                pool.clone(),
                crate::subscribers(&pool, &config, messages.clone(), &gateways),
            );
            Self {
                router: build(pool.clone(), &config, &gateways, openapi::spec()).unwrap(),
                pool,
                dispatcher,
                messages,
                file_storage: gateways.file_storage.clone(),
            }
        }

        async fn sent_code(&self) -> String {
            self.dispatcher.deliver_pending().await;
            self.messages
                .0
                .lock()
                .unwrap()
                .iter()
                .rev()
                .flat_map(|message| message.body.split_whitespace())
                .find(|word| word.len() == 6 && word.bytes().all(|byte| byte.is_ascii_digit()))
                .unwrap()
                .to_string()
        }

        async fn sent_with(&self, template: &str) -> Vec<notification::Message> {
            self.dispatcher.deliver_pending().await;
            self.messages
                .0
                .lock()
                .unwrap()
                .iter()
                .filter(|message| message.template.to_string() == template)
                .cloned()
                .collect()
        }

        async fn call(
            &self,
            method: &str,
            path: &str,
            credential: Option<&str>,
            company: Option<&str>,
            body: Option<Value>,
        ) -> (StatusCode, axum::http::HeaderMap, Value) {
            let mut builder = Request::builder()
                .method(method)
                .uri(path)
                .header("origin", "https://app.example.com")
                .header("content-type", "application/json");
            if let Some(credential) = credential {
                builder = if credential.starts_with("Bearer ") {
                    builder.header("authorization", credential)
                } else {
                    builder.header("cookie", format!("session={credential}"))
                };
            }
            if let Some(company) = company {
                builder = builder.header("x-company-id", company);
            }
            let request = builder
                .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                .unwrap();
            let response = self.router.clone().oneshot(request).await.unwrap();
            let status = response.status();
            let headers = response.headers().clone();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (
                status,
                headers,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        }

        async fn after_delivery<T>(&self, query: &str) -> T
        where
            T: for<'r> sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres> + Send + Unpin,
        {
            self.dispatcher.deliver_pending().await;
            sqlx::query_scalar(sqlx::AssertSqlSafe(query.to_string()))
                .fetch_one(&self.pool)
                .await
                .unwrap()
        }

        async fn sign_up_and_log_in(&self) -> String {
            let (status, _, _) = self
                .call(
                    "POST",
                    "/users",
                    None,
                    None,
                    Some(json!({
                        "name": "Dora",
                        "email": "dora@example.com",
                        "phone": "(14) 95555-5555",
                        "document": "390.533.447-05",
                        "confirmation_channel": "email"
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED);
            let code = self.sent_code().await;
            let template: String = self
                .after_delivery("SELECT template FROM notification.deliveries")
                .await;
            assert_eq!(template, "sign_up_code");

            let (status, headers, body) = self
                .call(
                    "POST",
                    "/auth/sessions",
                    None,
                    None,
                    Some(json!({ "contact": "dora@example.com", "code": code })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
            let _: Uuid = self
                .after_delivery("SELECT id FROM party.users WHERE confirmed_at IS NOT NULL")
                .await;
            sqlx::query(
                "UPDATE party.users SET phone_proven_at = now() WHERE email = 'dora@example.com'",
            )
            .execute(&self.pool)
            .await
            .unwrap();
            headers["set-cookie"]
                .to_str()
                .unwrap()
                .trim_start_matches("session=")
                .split(';')
                .next()
                .unwrap()
                .to_string()
        }

        async fn company_of(&self, token: &str) -> String {
            let (status, _, body) = self
                .call(
                    "POST",
                    "/companies",
                    Some(token),
                    None,
                    Some(json!({
                        "name": "Cerealista Boa Safra",
                        "document": "11.222.333/0001-81",
                        "kind": "grain_merchant"
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
            body["data"]["id"].as_str().unwrap().to_string()
        }
    }

    use uuid::Uuid;

    #[sqlx::test]
    async fn the_main_flow_works_end_to_end_with_a_real_session(pool: PgPool) {
        let api = Running::start(pool).await;

        let token = api.sign_up_and_log_in().await;

        let (status, _, me) = api.call("GET", "/me", Some(&token), None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(me["data"]["email"], "dora@example.com");
        assert!(me["data"]["confirmed_at"].is_string());

        let company = api.company_of(&token).await;
        let (status, _, companies) = api
            .call("GET", "/companies", Some(&token), None, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(companies["meta"]["total"], 1);
        assert_eq!(companies["data"][0]["membership"]["role"], "owner");

        let (status, _, partner) = api
            .call(
                "POST",
                "/partners",
                Some(&token),
                Some(&company),
                Some(json!({
                    "name": "João da Silva",
                    "phone": "(14) 98888-7777",
                    "document": "529.982.247-25",
                    "types": ["producer"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{partner}");
        let (status, _, partners) = api
            .call(
                "GET",
                "/partners?search=joao",
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(partners["meta"]["total"], 1);

        let (status, _, sessions) = api
            .call("GET", "/auth/sessions", Some(&token), None, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(sessions["data"][0]["current"], true);

        let (status, headers, _) = api
            .call("DELETE", "/auth/sessions/current", Some(&token), None, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            headers["set-cookie"]
                .to_str()
                .unwrap()
                .contains("Max-Age=0")
        );
        let (status, _, _) = api.call("GET", "/me", Some(&token), None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let records: Vec<Value> = sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'RequestHandled' AND payload->'payload'->>'route' = '/partners'
             ORDER BY created_at, id",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["company_id"], company.as_str());
        assert_eq!(records[1]["params"]["query"]["search"], "[anonymized]");
    }

    async fn audited_search(api: &Running, route: &str) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload->'payload'->'params'->'query' FROM outbox.events
             WHERE event_type = 'RequestHandled' AND payload->'payload'->>'route' = $1
             ORDER BY created_at, id",
        )
        .bind(route)
        .fetch_all(&api.pool)
        .await
        .unwrap()
    }

    #[sqlx::test]
    async fn the_tasks_people_picker_records_its_search_anonymized(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;

        let (status, _, people) = api
            .call(
                "GET",
                "/tasks/people?search=Jo%C3%A3o",
                Some(&token),
                Some(&company),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{people}");
        assert_eq!(
            audited_search(&api, "/tasks/people").await,
            [json!({ "search": "[anonymized]" })]
        );
    }

    #[sqlx::test]
    async fn member_names_answers_through_the_app_and_records_its_search_anonymized(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;

        let (status, _, names) = api
            .call(
                "GET",
                "/member-names?search=Jo%C3%A3o",
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        let (all_status, _, all) = api
            .call("GET", "/member-names", Some(&token), Some(&company), None)
            .await;

        assert_eq!(status, StatusCode::OK, "{names}");
        assert_eq!(all_status, StatusCode::OK, "{all}");
        assert_eq!(all["meta"]["total"], 1);
        let keys: Vec<&String> = all["data"][0].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["name", "user_id"]);
        assert_eq!(
            audited_search(&api, "/member-names").await,
            [json!({ "search": "[anonymized]" }), json!({})]
        );
    }

    #[sqlx::test]
    async fn a_sign_up_and_a_partner_registration_end_up_in_the_audit(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let (status, _, partner) = api
            .call(
                "POST",
                "/partners",
                Some(&token),
                Some(&company),
                Some(json!({
                    "name": "João da Silva",
                    "phone": "(14) 98888-7777",
                    "document": "529.982.247-25",
                    "types": ["producer"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{partner}");
        api.dispatcher.deliver_pending().await;

        let (status, _, changes) = api
            .call(
                "GET",
                "/change-records?entity=partner",
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        let (_, _, requests) = api
            .call(
                "GET",
                "/request-records?route=/partners&method=post",
                Some(&token),
                Some(&company),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{changes}");
        assert_eq!(changes["meta"]["total"], 1);
        let change = &changes["data"][0];
        assert_eq!(change["action"], "party.partner.register");
        assert_eq!(change["entity_id"], partner["data"]["id"]);
        assert_eq!(change["actor_kind"], "user");
        assert_eq!(change["actor_name"], "Dora");
        assert_eq!(change["after"]["name"], "João da Silva");
        assert_eq!(requests["meta"]["total"], 1, "{requests}");
        assert_eq!(requests["data"][0]["status"], 201);
        assert_eq!(requests["data"][0]["actor_name"], "Dora");
        assert_eq!(requests["data"][0]["request_id"], change["request_id"]);
        let sign_up: (i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM audit.change_records
                WHERE action = 'party.user.register' AND company_id IS NULL),
               (SELECT count(*) FROM audit.request_records
                WHERE route = '/users' AND method = 'POST' AND company_id IS NULL)",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(sign_up, (1, 1));
    }

    async fn confirmed_user_ana(api: &Running) -> Uuid {
        let (status, _, body) = api
            .call(
                "POST",
                "/users",
                None,
                None,
                Some(json!({
                    "name": "Ana",
                    "email": "ana@example.com",
                    "phone": "(14) 99999-9999",
                    "document": "529.982.247-25",
                    "confirmation_channel": "email"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        sqlx::query_scalar(
            "UPDATE party.users SET confirmed_at = now(), email_proven_at = now(), phone_proven_at = now()
             WHERE email = 'ana@example.com' RETURNING id",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap()
    }

    async fn add_ana(api: &Running, token: &str, company: &str) -> String {
        let (status, _, body) = api
            .call(
                "POST",
                "/members",
                Some(token),
                Some(company),
                Some(json!({
                    "contact": "ana@example.com",
                    "role": "restricted",
                    "permissions": ["partner:read"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"]["id"].as_str().unwrap().to_string()
    }

    #[sqlx::test]
    async fn ac7_and_ac9_an_added_member_is_told_by_email_and_whatsapp_and_each_message_is_a_delivery(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let ana = confirmed_user_ana(&api).await;

        add_ana(&api, &token, &company).await;

        let sent = api.sent_with("member_added").await;
        assert_eq!(sent.len(), 2);
        let body = "Você foi adicionado à companhia Cerealista Boa Safra no Safra. Para acessar, entre com o seu e-mail ou telefone.";
        let email = &sent[0];
        assert_eq!(email.channel.as_str(), "email");
        assert_eq!(email.destination, "ana@example.com");
        assert_eq!(
            email.subject.as_deref(),
            Some("Você foi adicionado à companhia Cerealista Boa Safra")
        );
        assert_eq!(email.body, body);
        let whatsapp = &sent[1];
        assert_eq!(whatsapp.channel.as_str(), "whatsapp");
        assert_eq!(whatsapp.destination, "+5514999999999");
        assert_eq!(whatsapp.subject, None);
        assert_eq!(whatsapp.body, body);

        let deliveries: Vec<(String, String, Uuid)> = sqlx::query_as(
            "SELECT channel, destination, user_id FROM notification.deliveries
             WHERE template = 'member_added' ORDER BY channel",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();
        assert_eq!(
            deliveries,
            [
                ("email".to_string(), "ana@example.com".to_string(), ana),
                ("whatsapp".to_string(), "+5514999999999".to_string(), ana),
            ]
        );
        let audits: Vec<Value> = sqlx::query_scalar(
            "SELECT jsonb_build_object(
                      'action', action, 'entity', entity, 'company_id', company_id,
                      'actor_kind', actor_kind, 'after', after,
                      'personal_fields', to_jsonb(personal_fields),
                      'subject_ids', to_jsonb(subject_ids))
             FROM audit.change_records
             WHERE action IN ('party.member.register', 'notification.delivery.register')
               AND after->>'template' IS DISTINCT FROM 'sign_up_code'
             ORDER BY occurred_at, id",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();
        let registered: Vec<&Value> = audits
            .iter()
            .filter(|audit| audit["action"] == "party.member.register")
            .collect();
        assert_eq!(registered.len(), 1);
        assert_eq!(registered[0]["subject_ids"], json!([ana]));
        let delivered: Vec<&Value> = audits
            .iter()
            .filter(|audit| {
                audit["action"] == "notification.delivery.register"
                    && audit["after"]["template"] == "member_added"
            })
            .collect();
        assert_eq!(delivered.len(), 2);
        for audit in delivered {
            assert_eq!(audit["entity"], "delivery");
            assert_eq!(audit["subject_ids"], json!([ana]));
            assert_eq!(audit["personal_fields"], json!(["/destination"]));
            assert_eq!(audit["company_id"], company.as_str());
            assert_eq!(audit["actor_kind"], "system");
            assert!(!audit.to_string().contains("Você foi adicionado"));
        }
        let pending: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'MemberAdded'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(pending, 0);
    }

    async fn partner_with_pix(api: &Running, token: &str, company: &str) -> String {
        let (status, _, partner) = api
            .call(
                "POST",
                "/partners",
                Some(token),
                Some(company),
                Some(json!({
                    "name": "João da Silva",
                    "phone": "(14) 98888-7777",
                    "document": "529.982.247-25",
                    "types": ["producer"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{partner}");
        let partner = partner["data"]["id"].as_str().unwrap().to_string();
        let (status, _, account) = api
            .call(
                "POST",
                &format!("/partners/{partner}/payment-accounts"),
                Some(token),
                Some(company),
                Some(json!({
                    "method": "pix",
                    "pix": { "key_type": "document", "key": "529.982.247-25" },
                    "notes": "pagar até as 16h"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{account}");
        partner
    }

    #[sqlx::test]
    async fn the_owners_are_told_of_a_partners_new_payment_account_only_in_the_bell(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;

        partner_with_pix(&api, &token, &company).await;

        assert!(
            api.sent_with("payment_account_changed").await.is_empty(),
            "the bell tells it"
        );
        let (status, _, told) = api
            .call(
                "GET",
                "/payment-account-changes",
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{told}");
        assert_eq!(told["total"], 1);
        assert_eq!(told["data"][0]["partner_name"], "João da Silva");
        assert_eq!(told["data"][0]["method"], "pix");
        assert_eq!(told["data"][0]["added"], true);
        assert_eq!(told["data"][0]["by_you"], true);
        assert!(!told.to_string().contains("52998224725"));
        let (status, _, farm) = api
            .call(
                "POST",
                "/companies",
                Some(&token),
                None,
                Some(json!({
                    "name": "Fazenda Santa Luzia",
                    "document": "11.444.777/0001-61",
                    "kind": "farm"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{farm}");
        let (status, _, counts) = api
            .call(
                "GET",
                "/payment-account-changes/companies",
                Some(&token),
                farm["data"]["id"].as_str(),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{counts}");
        assert_eq!(
            counts,
            json!({ "data": [{ "company_id": company, "total": 1 }] })
        );
        let pending: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'PartnerPaymentAccountChanged'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(pending, 0);
    }

    #[sqlx::test]
    async fn the_audit_of_a_reference_price_hides_the_price_and_the_shareholder_from_an_auditor(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let call = |method: &'static str, path: &'static str, body: serde_json::Value| {
            let (api, token, company) = (&api, token.clone(), company.clone());
            async move {
                api.call(method, path, Some(&token), Some(&company), Some(body))
                    .await
            }
        };
        let (status, _, partner) = call(
            "POST",
            "/partners",
            json!({ "name": "Magno Antônio", "document": "529.982.247-25", "types": ["producer"] }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{partner}");
        let partner = partner["data"]["id"].as_str().unwrap().to_string();
        let (status, _, settings) = call(
            "PATCH",
            "/finance/settings",
            json!({ "shareholder_ids": [partner] }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{settings}");
        let (_, _, corn) = call(
            "POST",
            "/products",
            json!({ "name": "Milho", "category": "grain", "subcategory": "corn", "unit": "kilogram" }),
        )
        .await;
        let (status, _, price) = call(
            "POST",
            "/shareholder-reference-prices",
            json!({ "partner_id": partner, "product_id": corn["data"]["id"], "price_per_sack": 6000 }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{price}");
        let (status, _, created) = call(
            "POST",
            "/integration-keys",
            json!({ "name": "Auditoria", "permissions": ["change_record:read"] }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let auditor = format!("Bearer {}", created["key"].as_str().unwrap());
        api.dispatcher.deliver_pending().await;
        let path = "/change-records?entity=shareholder_reference_price";

        let (status, _, hidden) = api.call("GET", path, Some(&auditor), None, None).await;
        let (_, _, owner) = api
            .call("GET", path, Some(&token), Some(&company), None)
            .await;

        assert_eq!(status, StatusCode::OK, "{hidden}");
        assert_eq!(hidden["meta"]["total"], 1, "{hidden}");
        let after = &hidden["data"][0]["after"];
        assert_eq!(after["price_per_sack"], "[restricted]");
        assert_eq!(after["partner_id"], "[restricted]");
        assert_eq!(owner["data"][0]["after"]["price_per_sack"], 6000, "{owner}");
        assert_eq!(owner["data"][0]["after"]["partner_id"], partner.as_str());
    }

    #[sqlx::test]
    async fn the_audit_of_a_payment_account_hides_its_values_from_a_reader_without_its_permission(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        partner_with_pix(&api, &token, &company).await;
        let mut keys = Vec::new();
        for (name, permissions) in [
            ("Auditoria", json!(["change_record:read"])),
            (
                "Auditoria das contas",
                json!(["change_record:read", "partner_payment_account:read"]),
            ),
        ] {
            let (status, _, created) = api
                .call(
                    "POST",
                    "/integration-keys",
                    Some(&token),
                    Some(&company),
                    Some(json!({ "name": name, "permissions": permissions })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{created}");
            keys.push(format!("Bearer {}", created["key"].as_str().unwrap()));
        }
        api.dispatcher.deliver_pending().await;
        let path = "/change-records?entity=partner_payment_account";

        let (status, _, hidden) = api.call("GET", path, Some(&keys[0]), None, None).await;
        let (_, _, shown) = api.call("GET", path, Some(&keys[1]), None, None).await;
        let (_, _, owner) = api
            .call("GET", path, Some(&token), Some(&company), None)
            .await;

        assert_eq!(status, StatusCode::OK, "{hidden}");
        assert_eq!(hidden["meta"]["total"], 1, "{hidden}");
        let after = &hidden["data"][0]["after"];
        assert_eq!(after["pix_key"], "[restricted]");
        assert_eq!(after["notes"], "[restricted]");
        assert_eq!(after["method"], "pix");
        assert_eq!(after["pix_key_type"], "document");
        assert!(!hidden.to_string().contains("52998224725"), "{hidden}");
        assert!(!hidden.to_string().contains("pagar até as 16h"), "{hidden}");
        let id = hidden["data"][0]["id"].as_str().unwrap();
        let (_, _, one) = api
            .call(
                "GET",
                &format!("/change-records/{id}"),
                Some(&keys[0]),
                None,
                None,
            )
            .await;
        assert_eq!(one["data"]["after"]["pix_key"], "[restricted]");
        for reader in [&shown, &owner] {
            assert_eq!(
                reader["data"][0]["after"]["pix_key"], "52998224725",
                "{reader}"
            );
            assert_eq!(reader["data"][0]["after"]["notes"], "pagar até as 16h");
        }
    }

    #[sqlx::test]
    async fn an_integration_key_can_read_but_never_write_payment_accounts(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let partner = partner_with_pix(&api, &token, &company).await;

        for permission in [
            "partner_payment_account:create",
            "partner_payment_account:update",
            "partner_payment_account:delete",
        ] {
            let (status, _, body) = api
                .call(
                    "POST",
                    "/integration-keys",
                    Some(&token),
                    Some(&company),
                    Some(json!({ "name": "ERP", "permissions": ["partner:read", permission] })),
                )
                .await;
            assert_eq!(
                status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{permission} {body}"
            );
            assert_eq!(body["error"]["code"], "invalid");
            assert_eq!(body["error"]["field"], "permissions");
        }
        let (status, _, created) = api
            .call(
                "POST",
                "/integration-keys",
                Some(&token),
                Some(&company),
                Some(json!({
                    "name": "ERP",
                    "permissions": ["partner:read", "partner_payment_account:read"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let key = format!("Bearer {}", created["key"].as_str().unwrap());
        let id = created["data"]["id"].as_str().unwrap();

        let (widened, _, body) = api
            .call(
                "PATCH",
                &format!("/integration-keys/{id}"),
                Some(&token),
                Some(&company),
                Some(json!({
                    "permissions": ["partner:read", "partner_payment_account:update"]
                })),
            )
            .await;
        let (listed, _, accounts) = api
            .call(
                "GET",
                &format!("/partners/{partner}/payment-accounts"),
                Some(&key),
                None,
                None,
            )
            .await;
        let (written, _, denied) = api
            .call(
                "POST",
                &format!("/partners/{partner}/payment-accounts"),
                Some(&key),
                None,
                Some(json!({ "method": "cash" })),
            )
            .await;

        assert_eq!(widened, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["field"], "permissions");
        assert_eq!(listed, StatusCode::OK, "{accounts}");
        assert_eq!(accounts["data"].as_array().unwrap().len(), 1);
        assert_eq!(written, StatusCode::FORBIDDEN, "{denied}");
        assert_eq!(denied["error"]["code"], "forbidden");
    }

    #[sqlx::test]
    async fn the_owners_are_told_of_a_withheld_taxs_new_payee_through_the_dispatcher(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let mut payees = Vec::new();
        for (name, phone, document) in [
            ("João da Silva", "(14) 98888-7777", "529.982.247-25"),
            ("Maria Lima", "(14) 97777-6666", "390.533.447-05"),
        ] {
            let (status, _, partner) = api
                .call(
                    "POST",
                    "/partners",
                    Some(&token),
                    Some(&company),
                    Some(json!({
                        "name": name,
                        "phone": phone,
                        "document": document,
                        "types": ["producer"]
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{partner}");
            payees.push(partner["data"]["id"].as_str().unwrap().to_string());
        }
        let (status, _, tax) = api
            .call(
                "POST",
                "/withholding-taxes",
                Some(&token),
                Some(&company),
                Some(json!({
                    "name": "Funrural",
                    "rate": "1.63",
                    "withheld_by_default": true,
                    "active": true,
                    "payee_id": payees[0],
                    "due_day": 20
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{tax}");
        let tax = tax["data"]["id"].as_str().unwrap().to_string();
        assert!(
            api.sent_with("withholding_tax_payment_changed")
                .await
                .is_empty()
        );

        let (status, _, updated) = api
            .call(
                "PATCH",
                &format!("/withholding-taxes/{tax}"),
                Some(&token),
                Some(&company),
                Some(json!({ "payee_id": payees[1] })),
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{updated}");
        let sent = api.sent_with("withholding_tax_payment_changed").await;
        let mut channels: Vec<String> = sent
            .iter()
            .map(|message| message.channel.as_str().to_string())
            .collect();
        channels.sort();
        assert_eq!(channels, ["email", "whatsapp"]);
        assert!(sent.iter().all(|message| {
            message.body.contains("na companhia Cerealista Boa Safra.")
                && message.body.contains("Antes, ele era pago a João da Silva")
                && message.body.contains("Agora, é pago a Maria Lima")
                && !message.body.contains("390.533.447-05")
                && !message.body.contains("39053344705")
        }));
    }

    #[sqlx::test]
    async fn ac14_a_payable_shows_its_partners_primary_payment_account(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let partner = partner_with_pix(&api, &token, &company).await;
        let (status, _, categories) = api
            .call(
                "GET",
                "/categories?per_page=100",
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{categories}");
        let energy = categories["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|category| category["name"] == "Energia")
            .unwrap()["id"]
            .clone();
        let (status, _, title) = api
            .call(
                "POST",
                "/titles",
                Some(&token),
                Some(&company),
                Some(json!({
                    "kind": "payable", "partner_id": partner, "description": "Adubo",
                    "category_id": energy,
                    "installments": [{ "due_on": "2026-04-10", "amount": 20_000 }]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{title}");

        let (status, _, detail) = api
            .call(
                "GET",
                &format!("/titles/{}", title["data"]["id"].as_str().unwrap()),
                Some(&token),
                Some(&company),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{detail}");
        assert_eq!(
            detail["data"]["partner_payment_account"],
            json!({
                "method": "pix",
                "pix": { "key_type": "document", "key": "52998224725" },
                "bank_account": null,
                "holder": null,
                "notes": "pagar até as 16h"
            })
        );
    }

    async fn integration_key(
        api: &Running,
        token: &str,
        company: &str,
        permissions: &[&str],
    ) -> String {
        let (status, _, created) = api
            .call(
                "POST",
                "/integration-keys",
                Some(token),
                Some(company),
                Some(json!({ "name": format!("Leitura {}", permissions.join(" ")), "permissions": permissions })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        format!("Bearer {}", created["key"].as_str().unwrap())
    }

    async fn title_to(
        api: &Running,
        token: &str,
        company: &str,
        kind: &str,
        category: &str,
        partner: &str,
    ) -> String {
        let (status, _, categories) = api
            .call(
                "GET",
                "/categories?per_page=100",
                Some(token),
                Some(company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{categories}");
        let category = categories["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|candidate| candidate["name"] == category)
            .unwrap()["id"]
            .clone();
        let (status, _, title) = api
            .call(
                "POST",
                "/titles",
                Some(token),
                Some(company),
                Some(json!({
                    "kind": kind, "partner_id": partner, "description": "Conta de teste",
                    "category_id": category,
                    "installments": [{ "due_on": "2026-04-10", "amount": 20_000 }]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{title}");
        title["data"]["id"].as_str().unwrap().to_string()
    }

    async fn title_detail(api: &Running, credential: &str, id: &str) -> (StatusCode, Value) {
        let (status, _, body) = api
            .call(
                "GET",
                &format!("/titles/{id}"),
                Some(credential),
                None,
                None,
            )
            .await;
        (status, body)
    }

    #[sqlx::test]
    async fn ac14_the_payment_account_follows_the_callers_permission_and_a_receivable_never_carries_it(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let joao = partner_with_pix(&api, &token, &company).await;
        let (status, _, maria) = api
            .call(
                "POST",
                "/partners",
                Some(&token),
                Some(&company),
                Some(json!({
                    "name": "Maria Lima",
                    "phone": "(14) 97777-6666",
                    "document": "390.533.447-05",
                    "types": ["producer"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{maria}");
        let maria = maria["data"]["id"].as_str().unwrap().to_string();
        let payable = title_to(&api, &token, &company, "payable", "Energia", &joao).await;
        let receivable = title_to(
            &api,
            &token,
            &company,
            "receivable",
            "Outras receitas",
            &joao,
        )
        .await;
        let without_account = title_to(&api, &token, &company, "payable", "Energia", &maria).await;
        let reader = integration_key(
            &api,
            &token,
            &company,
            &["title:read", "partner_payment_account:read"],
        )
        .await;
        let clerk = integration_key(&api, &token, &company, &["title:read"]).await;
        let account = json!({
            "method": "pix",
            "pix": { "key_type": "document", "key": "52998224725" },
            "bank_account": null,
            "holder": null,
            "notes": "pagar até as 16h"
        });

        let (status, read) = title_detail(&api, &reader, &payable).await;
        assert_eq!(status, StatusCode::OK, "{read}");
        assert_eq!(read["data"]["partner_payment_account"], account);
        let (_, hidden) = title_detail(&api, &clerk, &payable).await;
        assert!(hidden["data"]["partner_payment_account"].is_null());
        assert!(
            hidden["data"]
                .as_object()
                .unwrap()
                .contains_key("partner_payment_account")
        );
        let (_, _, owner_sees) = api
            .call(
                "GET",
                &format!("/titles/{payable}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(owner_sees["data"]["partner_payment_account"], account);
        let (_, income) = title_detail(&api, &reader, &receivable).await;
        assert!(
            income["data"]
                .as_object()
                .unwrap()
                .contains_key("partner_payment_account")
        );
        assert!(income["data"]["partner_payment_account"].is_null());
        let (_, none) = title_detail(&api, &reader, &without_account).await;
        assert!(none["data"]["partner_payment_account"].is_null());
        let (status, _, list) = api.call("GET", "/titles", Some(&reader), None, None).await;
        assert_eq!(status, StatusCode::OK, "{list}");
        assert_eq!(list["data"].as_array().unwrap().len(), 3);
        for row in list["data"].as_array().unwrap() {
            assert!(row.get("partner_payment_account").is_none());
        }
    }

    #[sqlx::test]
    async fn ac8_a_member_removed_before_the_message_went_out_is_told_nothing(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        confirmed_user_ana(&api).await;
        let member_id = add_ana(&api, &token, &company).await;
        let (status, _, body) = api
            .call(
                "DELETE",
                &format!("/members/{member_id}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");

        let sent = api.sent_with("member_added").await;

        assert!(sent.is_empty());
        let deliveries: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM notification.deliveries WHERE template = 'member_added'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(deliveries, 0);
        let handled: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM notification.inbox WHERE subscriber = 'notification.MemberAdded'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(handled, 1);
        let pending: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'MemberAdded'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(pending, 0);
    }

    #[sqlx::test]
    async fn a_sign_up_code_is_a_delivery_that_never_stores_the_code(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        assert!(!token.is_empty());

        let stored: Vec<String> = sqlx::query_scalar(
            "SELECT row_to_json(d)::text FROM notification.deliveries d
             UNION ALL SELECT payload::text FROM outbox.events
             UNION ALL SELECT row_to_json(i)::text FROM notification.inbox i",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();

        assert!(!stored.is_empty());
        let code = api
            .messages
            .0
            .lock()
            .unwrap()
            .iter()
            .flat_map(|message| message.body.split_whitespace())
            .find(|word| word.len() == 6 && word.bytes().all(|byte| byte.is_ascii_digit()))
            .unwrap()
            .to_string();
        for text in stored {
            assert!(!text.contains(&code), "{text}");
        }
    }

    #[sqlx::test]
    async fn the_route_template_and_its_parameters_are_recorded(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let missing = Uuid::now_v7();

        let (status, _, _) = api
            .call(
                "GET",
                &format!("/partners/{missing}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        let record: Value = api
            .after_delivery(
                "SELECT jsonb_build_object('params', params, 'status', status)
                 FROM audit.request_records WHERE route = '/partners/{id}'",
            )
            .await;
        assert_eq!(record["params"]["path"]["id"], missing.to_string());
        assert_eq!(record["status"], 404);
    }

    #[sqlx::test]
    async fn a_request_the_middleware_rejects_is_recorded_with_its_route_template(pool: PgPool) {
        let api = Running::start(pool).await;
        let id = Uuid::now_v7();

        let (status, _, _) = api
            .call(
                "GET",
                &format!("/partners/{id}"),
                Some("unknown"),
                None,
                None,
            )
            .await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let record: Value = api
            .after_delivery(
                "SELECT jsonb_build_object(
                          'route', route, 'params', params,
                          'actor_kind', actor_kind, 'actor_id', actor_id)
                 FROM audit.request_records WHERE status = 401",
            )
            .await;
        assert_eq!(record["route"], "/partners/{id}");
        assert_eq!(record["params"]["path"]["id"], id.to_string());
        assert_eq!(record["actor_kind"], "anonymous");
        assert_eq!(record["actor_id"], Value::Null);
    }

    #[sqlx::test]
    async fn a_user_who_is_not_a_member_of_the_header_company_gets_403(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        let (status, _, body) = api
            .call(
                "GET",
                "/partners",
                Some(&token),
                Some(&Uuid::now_v7().to_string()),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "forbidden");
    }

    #[sqlx::test]
    async fn a_stale_company_header_never_locks_the_user_out_of_routes_without_a_company(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let stale = Uuid::now_v7().to_string();

        for header in [stale.as_str(), "not-a-uuid"] {
            for path in ["/me", "/companies", "/permissions", "/auth/sessions"] {
                let (status, _, _) = api
                    .call("GET", path, Some(&token), Some(header), None)
                    .await;
                assert_eq!(status, StatusCode::OK, "{path} {header}");
            }
        }
        let (status, _, body) = api
            .call("GET", "/partners", Some(&token), Some("not-a-uuid"), None)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "bad_request");
    }

    #[sqlx::test]
    async fn an_integration_key_works_with_its_permissions_until_its_company_is_removed(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let (status, _, created) = api
            .call(
                "POST",
                "/integration-keys",
                Some(&token),
                Some(&company),
                Some(json!({ "name": "Automação da balança", "permissions": ["partner:read"] })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let key = format!("Bearer {}", created["key"].as_str().unwrap());

        let (allowed, _, _) = api.call("GET", "/partners", Some(&key), None, None).await;
        let (denied, _, _) = api.call("GET", "/members", Some(&key), None, None).await;
        let (keys, _, _) = api
            .call("GET", "/integration-keys", Some(&key), None, None)
            .await;
        assert_eq!(allowed, StatusCode::OK);
        assert_eq!(denied, StatusCode::FORBIDDEN);
        assert_eq!(keys, StatusCode::FORBIDDEN);

        let (status, _, _) = api
            .call("DELETE", "/company", Some(&token), Some(&company), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        let _: Uuid = api
            .after_delivery("SELECT id FROM auth.integration_keys WHERE revoked_at IS NOT NULL")
            .await;
        let (status, _, _) = api.call("GET", "/partners", Some(&key), None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test]
    async fn the_permission_catalog_is_served_to_logged_in_users(pool: PgPool) {
        let api = Running::start(pool).await;
        let (anonymous, _, _) = api.call("GET", "/permissions", None, None, None).await;
        let token = api.sign_up_and_log_in().await;

        let (status, _, body) = api
            .call("GET", "/permissions", Some(&token), None, None)
            .await;

        assert_eq!(anonymous, StatusCode::UNAUTHORIZED);
        assert_eq!(status, StatusCode::OK);
        let catalog: Vec<String> = serde_json::from_value(body["data"].clone()).unwrap();
        assert_eq!(
            catalog,
            permission_catalog(false)
                .iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
        );
    }

    fn camera_codes() -> Vec<String> {
        monitoring::PERMISSIONS
            .iter()
            .map(|code| code.to_string())
            .collect()
    }

    fn implied_besides_the_cameras() -> Value {
        json!({
            "employee_payment:read": ["salary:read"],
            "movement:create": ["stock_entry_exit:create"],
            "payroll:read": ["salary:read"],
            "title:read": ["title_without_salary:read", "salary:read"],
            "title_without_salary:read": ["title:read"]
        })
    }

    fn implied_with_the_cameras() -> Value {
        let mut implied = implied_besides_the_cameras();
        implied["camera:watch"] = json!(["camera:read"]);
        implied
    }

    fn assert_every_listed_code_is_served(body: &serde_json::Value) {
        let data: Vec<String> = serde_json::from_value(body["data"].clone()).unwrap();
        let not_configured: Vec<String> =
            serde_json::from_value(body["not_configured"].clone()).unwrap();
        let implied: std::collections::BTreeMap<String, Vec<String>> =
            serde_json::from_value(body["implied"].clone()).unwrap();
        for code in not_configured
            .iter()
            .chain(implied.keys())
            .chain(implied.values().flatten())
        {
            assert!(data.contains(code), "{code}");
        }
    }

    #[sqlx::test]
    async fn with_the_cameras_off_the_catalog_has_no_camera_code_nor_implication(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        let (status, _, body) = api
            .call("GET", "/permissions", Some(&token), None, None)
            .await;

        assert_eq!(status, StatusCode::OK);
        assert!(
            !body["data"]
                .as_array()
                .unwrap()
                .iter()
                .any(|code| code.as_str().unwrap().starts_with("camera:"))
        );
        assert_eq!(body["implied"], implied_besides_the_cameras());
        assert_eq!(body["not_configured"], json!([]));
        assert_every_listed_code_is_served(&body);
    }

    #[sqlx::test]
    async fn with_the_cameras_on_and_no_media_the_camera_codes_are_not_configured(pool: PgPool) {
        let api = Running::start_with(
            pool,
            Config {
                cameras_enabled: true,
                ..config(Environment::Production)
            },
        )
        .await;
        let token = api.sign_up_and_log_in().await;

        let (status, _, body) = api
            .call("GET", "/permissions", Some(&token), None, None)
            .await;

        assert_eq!(status, StatusCode::OK);
        let data: Vec<String> = serde_json::from_value(body["data"].clone()).unwrap();
        for code in camera_codes() {
            assert!(data.contains(&code), "{code}");
        }
        assert_eq!(body["not_configured"], json!(camera_codes()));
        assert_eq!(body["implied"], implied_with_the_cameras());
        assert_every_listed_code_is_served(&body);
    }

    #[test]
    fn with_the_media_configured_no_code_is_left_not_configured() {
        let catalog = permission_catalog(true);

        let body = serde_json::to_value(permissions_body(&catalog, true)).unwrap();

        assert_eq!(body["not_configured"], json!([]));
        assert_eq!(body["implied"], implied_with_the_cameras());
        assert_every_listed_code_is_served(&body);
    }

    #[test]
    fn every_code_of_the_implied_permissions_is_in_the_full_catalog() {
        let catalog = permission_catalog(true);

        for (implier, implied) in shared_kernel::value_objects::IMPLIED_PERMISSIONS {
            assert!(catalog.contains(implier), "{implier}");
            for code in *implied {
                assert!(catalog.contains(code), "{code}");
            }
        }
    }

    #[test]
    fn an_implication_whose_codes_are_not_all_served_is_left_out() {
        let body = serde_json::to_value(permissions_body(&["camera:watch"], false)).unwrap();

        assert_eq!(body["implied"], json!({}));
        assert_eq!(body["not_configured"], json!(["camera:watch"]));
    }

    #[sqlx::test]
    async fn an_integration_key_cannot_read_the_permission_catalog(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let (_, _, created) = api
            .call(
                "POST",
                "/integration-keys",
                Some(&token),
                Some(&company),
                Some(json!({ "name": "Automação da balança", "permissions": ["partner:read"] })),
            )
            .await;
        let key = format!("Bearer {}", created["key"].as_str().unwrap());

        let (status, _, body) = api
            .call("GET", "/permissions", Some(&key), None, None)
            .await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "forbidden");
    }

    #[sqlx::test]
    async fn a_stale_cookie_stops_the_login_once_and_is_cleared_so_the_next_try_works(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let body = || Some(json!({ "contact": "ninguem@example.com" }));

        let (stale, headers, error) = api
            .call(
                "POST",
                "/auth/codes",
                Some("expired-or-unknown"),
                None,
                body(),
            )
            .await;
        let (retry, _, accepted) = api.call("POST", "/auth/codes", None, None, body()).await;

        assert_eq!(stale, StatusCode::UNAUTHORIZED);
        assert_eq!(error["error"]["code"], "unauthenticated");
        let cleared = headers["set-cookie"].to_str().unwrap();
        assert!(cleared.starts_with("session=;"));
        assert!(cleared.contains("Max-Age=0"));
        assert_eq!(retry, StatusCode::ACCEPTED);
        assert_eq!(accepted, json!({ "data": { "status": "accepted" } }));
    }

    #[sqlx::test]
    async fn both_ways_of_clearing_the_cookie_send_exactly_the_same_cookie(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        let (status, by_logout, _) = api
            .call("DELETE", "/auth/sessions/current", Some(&token), None, None)
            .await;
        let (stale, by_middleware, _) = api.call("GET", "/me", Some(&token), None, None).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(stale, StatusCode::UNAUTHORIZED);
        assert_eq!(by_logout["set-cookie"], by_middleware["set-cookie"]);
        assert_eq!(
            by_logout["set-cookie"],
            "session=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0"
        );
    }

    #[sqlx::test]
    async fn the_session_routes_that_change_data_need_an_allowed_origin_with_the_cookie(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let attempt = |method: &'static str, uri: &'static str, origin: Option<&'static str>| {
            let mut builder = Request::builder()
                .method(method)
                .uri(uri)
                .header("cookie", format!("session={token}"));
            if let Some(origin) = origin {
                builder = builder.header("origin", origin);
            }
            builder.body(Body::empty()).unwrap()
        };

        for (method, uri) in [
            ("DELETE", "/auth/sessions"),
            ("DELETE", "/auth/sessions/current"),
        ] {
            for origin in [None, Some("https://evil.example.com")] {
                let response = api
                    .router
                    .clone()
                    .oneshot(attempt(method, uri, origin))
                    .await
                    .unwrap();

                assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {uri}");
            }
            let (status, _, _) = api.call("GET", "/me", Some(&token), None, None).await;
            assert_eq!(status, StatusCode::OK, "{method} {uri}");
        }

        let response = api
            .router
            .clone()
            .oneshot(attempt(
                "DELETE",
                "/auth/sessions",
                Some("https://app.example.com"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            response.headers()["set-cookie"]
                .to_str()
                .unwrap()
                .contains("Max-Age=0")
        );
        let (status, _, _) = api.call("GET", "/me", Some(&token), None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test]
    async fn the_tasks_and_staff_routes_need_an_allowed_origin_and_a_company_of_the_user(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;

        for uri in ["/areas", "/employees"] {
            for origin in [None, Some("https://evil.example.com")] {
                let mut builder = Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("cookie", format!("session={token}"))
                    .header("x-company-id", &company)
                    .header("content-type", "application/json");
                if let Some(origin) = origin {
                    builder = builder.header("origin", origin);
                }
                let response = api
                    .router
                    .clone()
                    .oneshot(builder.body(Body::from(r#"{"name":"Barracão"}"#)).unwrap())
                    .await
                    .unwrap();

                assert_eq!(response.status(), StatusCode::FORBIDDEN, "{uri} {origin:?}");
            }
            let foreign = Uuid::now_v7().to_string();
            let (status, _, body) = api
                .call("GET", uri, Some(&token), Some(&foreign), None)
                .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
            assert_eq!(body["error"]["code"], "forbidden", "{uri}");
            let (status, _, _) = api
                .call("GET", uri, Some(&token), Some("not-a-uuid"), None)
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
        }
        let areas: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks.areas")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(areas, 0);

        let (status, _, area) = api
            .call(
                "POST",
                "/areas",
                Some(&token),
                Some(&company),
                Some(json!({ "name": "Barracão" })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{area}");
    }

    fn session_cookie(headers: &axum::http::HeaderMap) -> String {
        headers["set-cookie"]
            .to_str()
            .unwrap()
            .trim_start_matches("session=")
            .split(';')
            .next()
            .unwrap()
            .to_string()
    }

    async fn register_joao(api: &Running, token: &str, company: &str) -> String {
        let (status, _, partner) = api
            .call(
                "POST",
                "/partners",
                Some(token),
                Some(company),
                Some(json!({
                    "name": "João da Silva",
                    "phone": "(14) 98888-7777",
                    "document": "529.982.247-25",
                    "types": ["producer"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{partner}");
        partner["data"]["id"].as_str().unwrap().to_string()
    }

    #[sqlx::test]
    async fn a_company_never_sees_the_audit_records_of_another_company(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company_a = api.company_of(&token).await;
        let (status, _, second) = api
            .call(
                "POST",
                "/companies",
                Some(&token),
                None,
                Some(json!({
                    "name": "Fazenda Santa Rita",
                    "document": "11.444.777/0001-61",
                    "kind": "farm"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{second}");
        let company_b = second["data"]["id"].as_str().unwrap().to_string();
        register_joao(&api, &token, &company_a).await;
        api.dispatcher.deliver_pending().await;
        let (_, _, in_a) = api
            .call(
                "GET",
                "/change-records?entity=partner",
                Some(&token),
                Some(&company_a),
                None,
            )
            .await;
        let change_of_a = in_a["data"][0]["id"].as_str().unwrap().to_string();
        let (_, _, requests_of_a) = api
            .call(
                "GET",
                "/request-records?route=/partners",
                Some(&token),
                Some(&company_a),
                None,
            )
            .await;
        let request_of_a = requests_of_a["data"][0]["id"].as_str().unwrap().to_string();
        assert_eq!(in_a["meta"]["total"], 1);
        assert_eq!(requests_of_a["meta"]["total"], 1);

        let (status, _, changes_in_b) = api
            .call(
                "GET",
                "/change-records?entity=partner",
                Some(&token),
                Some(&company_b),
                None,
            )
            .await;
        let (_, _, requests_in_b) = api
            .call(
                "GET",
                "/request-records?route=/partners",
                Some(&token),
                Some(&company_b),
                None,
            )
            .await;
        let (change_status, _, change_error) = api
            .call(
                "GET",
                &format!("/change-records/{change_of_a}"),
                Some(&token),
                Some(&company_b),
                None,
            )
            .await;
        let (request_status, _, request_error) = api
            .call(
                "GET",
                &format!("/request-records/{request_of_a}"),
                Some(&token),
                Some(&company_b),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(changes_in_b["meta"]["total"], 0, "{changes_in_b}");
        assert_eq!(requests_in_b["meta"]["total"], 0, "{requests_in_b}");
        assert_eq!(change_status, StatusCode::NOT_FOUND);
        assert_eq!(change_error["error"]["code"], "not_found");
        assert_eq!(request_status, StatusCode::NOT_FOUND);
        assert_eq!(request_error["error"]["code"], "not_found");
    }

    #[sqlx::test]
    async fn the_audit_reads_need_their_own_permissions_and_are_audited(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        register_joao(&api, &token, &company).await;
        let mut keys = Vec::new();
        for (name, permission) in [
            ("Leitor de alterações", "change_record:read"),
            ("Leitor de requisições", "request_record:read"),
            ("Leitor de parceiros", "partner:read"),
        ] {
            let (status, _, created) = api
                .call(
                    "POST",
                    "/integration-keys",
                    Some(&token),
                    Some(&company),
                    Some(json!({ "name": name, "permissions": [permission] })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{created}");
            keys.push(format!("Bearer {}", created["key"].as_str().unwrap()));
        }
        let (changes_key, requests_key, other_key) = (&keys[0], &keys[1], &keys[2]);
        api.dispatcher.deliver_pending().await;

        let (changes, _, changes_body) = api
            .call("GET", "/change-records", Some(changes_key), None, None)
            .await;
        let (changes_by_request_key, _, _) = api
            .call("GET", "/change-records", Some(requests_key), None, None)
            .await;
        let (requests_by_change_key, _, _) = api
            .call("GET", "/request-records", Some(changes_key), None, None)
            .await;
        let (changes_by_other_key, _, _) = api
            .call("GET", "/change-records", Some(other_key), None, None)
            .await;
        let (requests_by_other_key, _, _) = api
            .call("GET", "/request-records", Some(other_key), None, None)
            .await;
        let change_id = changes_body["data"][0]["id"].as_str().unwrap().to_string();
        let (one_by_request_key, _, _) = api
            .call(
                "GET",
                &format!("/change-records/{change_id}"),
                Some(requests_key),
                None,
                None,
            )
            .await;
        let (one_by_change_key, _, _) = api
            .call(
                "GET",
                &format!("/change-records/{change_id}"),
                Some(changes_key),
                None,
                None,
            )
            .await;
        api.dispatcher.deliver_pending().await;
        let (requests, _, requests_body) = api
            .call(
                "GET",
                "/request-records?route=/change-records&method=get",
                Some(requests_key),
                None,
                None,
            )
            .await;

        assert_eq!(changes, StatusCode::OK, "{changes_body}");
        assert_eq!(changes_by_request_key, StatusCode::FORBIDDEN);
        assert_eq!(requests_by_change_key, StatusCode::FORBIDDEN);
        assert_eq!(changes_by_other_key, StatusCode::FORBIDDEN);
        assert_eq!(requests_by_other_key, StatusCode::FORBIDDEN);
        assert_eq!(one_by_request_key, StatusCode::FORBIDDEN);
        assert_eq!(one_by_change_key, StatusCode::OK);
        assert_eq!(requests, StatusCode::OK, "{requests_body}");
        let reads: Vec<&Value> = requests_body["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|record| record["actor_kind"] == "integration")
            .collect();
        assert!(reads.len() >= 3, "{requests_body}");
        assert!(reads.iter().any(
            |record| record["actor_name"] == "Leitor de alterações" && record["status"] == 200
        ));
        assert!(reads.iter().any(
            |record| record["actor_name"] == "Leitor de requisições" && record["status"] == 403
        ));
    }

    #[sqlx::test]
    async fn a_purged_partner_is_anonymized_in_the_audit_through_the_whole_flow(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let partner_id = register_joao(&api, &token, &company).await;
        let (status, _, updated) = api
            .call(
                "PATCH",
                &format!("/partners/{partner_id}"),
                Some(&token),
                Some(&company),
                Some(json!({ "name": "João Silva Júnior" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{updated}");
        api.dispatcher.deliver_pending().await;
        let uri = format!("/change-records?entity=partner&entity_id={partner_id}");
        let (_, _, before_the_purge) = api
            .call("GET", &uri, Some(&token), Some(&company), None)
            .await;
        assert_eq!(before_the_purge["meta"]["total"], 2, "{before_the_purge}");
        assert!(before_the_purge.to_string().contains("João Silva Júnior"));

        let (status, _, purged) = api
            .call(
                "POST",
                &format!("/partners/{partner_id}/purge"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{purged}");
        api.dispatcher.deliver_pending().await;

        let (_, _, after_the_purge) = api
            .call("GET", &uri, Some(&token), Some(&company), None)
            .await;
        assert_eq!(after_the_purge["meta"]["total"], 4, "{after_the_purge}");
        let text = after_the_purge.to_string();
        for personal in [
            "João",
            "Silva",
            "988887777",
            "98888-7777",
            "529.982",
            "52998224725",
        ] {
            assert!(!text.contains(personal), "{personal}: {text}");
        }
        for record in after_the_purge["data"].as_array().unwrap() {
            assert!(record["anonymized_at"].is_string(), "{record}");
            if record["actor_kind"] == "system" {
                assert_eq!(record["action"], "finance.partner_purged", "{record}");
                assert!(
                    record["before"].is_null() && record["after"].is_null(),
                    "{record}"
                );
            } else {
                assert_eq!(record["actor_name"], "Dora");
            }
        }
        let (still_there, in_plain_text): (i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM audit.change_records
                WHERE subject_ids @> ARRAY[$1]::uuid[]),
               (SELECT count(*) FROM audit.change_records
                WHERE before::text ~ 'Silva|988887777|98888-7777|52998224725'
                   OR after::text ~ 'Silva|988887777|98888-7777|52998224725')",
        )
        .bind(partner_id.parse::<Uuid>().unwrap())
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!((still_there, in_plain_text), (0, 0));
        let (_, _, anonymizations) = api
            .call(
                "GET",
                "/change-records?action=audit.records.anonymize",
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(anonymizations["meta"]["total"], 1, "{anonymizations}");
        assert_eq!(anonymizations["data"][0]["actor_kind"], "system");
        assert_eq!(anonymizations["data"][0]["entity"], "partner");
        let counts = &anonymizations["data"][0]["after"];
        assert_eq!(counts["request_records"], 0);
        assert!(
            [2, 3].contains(&counts["change_records"].as_i64().unwrap()),
            "{counts}"
        );
        assert_eq!(counts.as_object().unwrap().len(), 2);
        assert!(!anonymizations.to_string().contains(&partner_id));
    }

    #[sqlx::test]
    async fn a_purged_user_is_replaced_in_the_audit_through_the_whole_flow(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let ana = confirmed_user_ana(&api).await;
        add_ana(&api, &token, &company).await;
        let (status, _, _) = api
            .call(
                "POST",
                "/auth/codes",
                None,
                None,
                Some(json!({ "contact": "ana@example.com" })),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let code = api.sent_code().await;
        let (status, headers, body) = api
            .call(
                "POST",
                "/auth/sessions",
                None,
                None,
                Some(json!({ "contact": "ana@example.com", "code": code })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let ana_token = session_cookie(&headers);
        let (status, _, _) = api
            .call("GET", "/partners", Some(&ana_token), Some(&company), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        api.dispatcher.deliver_pending().await;
        sqlx::query(
            "UPDATE audit.request_records
             SET ip = '203.0.113.9', user_agent = 'Mozilla/5.0' WHERE actor_id = $1",
        )
        .bind(ana)
        .execute(&api.pool)
        .await
        .unwrap();
        let (_, _, by_ana) = api
            .call(
                "GET",
                &format!("/request-records?actor_id={ana}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert!(by_ana["meta"]["total"].as_i64().unwrap() >= 1, "{by_ana}");
        assert_eq!(by_ana["data"][0]["actor_name"], "Ana");

        let before_the_purge: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit.change_records
             WHERE before::text ~ 'ana@example.com|99999-9999|5514999999999|52998224725|529\\.982|\"Ana\"'
                OR after::text ~ 'ana@example.com|99999-9999|5514999999999|52998224725|529\\.982|\"Ana\"'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert!(before_the_purge >= 2, "{before_the_purge}");

        let (status, _, purged) = api
            .call("POST", "/me/purge", Some(&ana_token), None, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{purged}");
        api.dispatcher.deliver_pending().await;

        let (_, _, after_the_purge) = api
            .call(
                "GET",
                &format!("/request-records?actor_id={ana}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(after_the_purge["meta"]["total"], 0, "{after_the_purge}");
        let (as_actor_or_subject, with_ip, with_personal_data): (i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM audit.request_records WHERE actor_id = $1)
                 + (SELECT count(*) FROM audit.change_records
                    WHERE actor_id = $1 OR subject_ids @> ARRAY[$1]::uuid[]),
               (SELECT count(*) FROM audit.request_records
                WHERE anonymized_at IS NOT NULL AND (ip IS NOT NULL OR user_agent IS NOT NULL)),
               (SELECT count(*) FROM audit.change_records
                WHERE before::text ~ 'ana@example.com|99999-9999|5514999999999|52998224725|529\\.982|\"Ana\"'
                   OR after::text ~ 'ana@example.com|99999-9999|5514999999999|52998224725|529\\.982|\"Ana\"')",
        )
        .bind(ana)
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(
            (as_actor_or_subject, with_ip, with_personal_data),
            (0, 0, 0)
        );
        let replaced: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit.request_records
             WHERE anonymized_at IS NOT NULL AND actor_kind = 'user'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert!(replaced >= 1);
        let (count, company_id, entity_id): (i64, Option<Uuid>, Uuid) = sqlx::query_as(
            "SELECT count(*) OVER (), company_id, entity_id FROM audit.change_records
             WHERE action = 'audit.records.anonymize' AND entity = 'user'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(count, 1);
        assert_eq!(company_id, None);
        assert_ne!(entity_id, ana);
    }

    #[sqlx::test]
    async fn a_company_purged_event_clears_the_states_and_keeps_who_did_what(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        register_joao(&api, &token, &company).await;
        api.dispatcher.deliver_pending().await;
        let company_id: Uuid = company.parse().unwrap();
        let mut connection = api.pool.acquire().await.unwrap();
        shared_kernel::outbox::enqueue_events(
            &mut connection,
            &[shared_kernel::events::EventEnvelope::new(
                &shared_kernel::Caller::system(None),
                &shared_kernel::events::CompanyPurged { company_id },
            )],
        )
        .await
        .unwrap();
        drop(connection);

        api.dispatcher.deliver_pending().await;

        let (status, _, changes) = api
            .call("GET", "/change-records", Some(&token), Some(&company), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{changes}");
        let records = changes["data"].as_array().unwrap();
        assert!(!records.is_empty());
        for record in records {
            if record["action"] == "audit.records.anonymize" {
                continue;
            }
            assert_eq!(record["before"], Value::Null, "{record}");
            assert_eq!(record["after"], Value::Null, "{record}");
            assert!(record["action"].is_string());
            assert!(record["occurred_at"].is_string());
        }
        assert!(
            records
                .iter()
                .any(|record| record["action"] == "party.partner.register"
                    && record["actor_name"] == "Dora")
        );
        let requests_with_ip_or_user: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit.request_records
             WHERE company_id = $1 AND actor_kind = 'user' AND anonymized_at IS NOT NULL",
        )
        .bind(company_id)
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(requests_with_ip_or_user, 0);
    }

    fn zip_entries(bytes: &[u8]) -> Vec<String> {
        let end = bytes
            .windows(4)
            .rposition(|window| window == [0x50, 0x4b, 0x05, 0x06])
            .unwrap();
        let count = u16::from_le_bytes([bytes[end + 10], bytes[end + 11]]) as usize;
        let mut at = u32::from_le_bytes([
            bytes[end + 16],
            bytes[end + 17],
            bytes[end + 18],
            bytes[end + 19],
        ]) as usize;
        let mut names = Vec::new();
        for _ in 0..count {
            assert_eq!(bytes[at..at + 4], [0x50, 0x4b, 0x01, 0x02]);
            let name_length = u16::from_le_bytes([bytes[at + 28], bytes[at + 29]]) as usize;
            let extra_length = u16::from_le_bytes([bytes[at + 30], bytes[at + 31]]) as usize;
            let comment_length = u16::from_le_bytes([bytes[at + 32], bytes[at + 33]]) as usize;
            names.push(String::from_utf8(bytes[at + 46..at + 46 + name_length].to_vec()).unwrap());
            at += 46 + name_length + extra_length + comment_length;
        }
        names
    }

    async fn rows_of_company(pool: &PgPool, company_id: Uuid) -> Vec<(String, i64)> {
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT table_schema || '.' || table_name FROM information_schema.columns
             WHERE column_name = 'company_id'
               AND table_schema IN ('party', 'inventory', 'weighing', 'finance', 'fiscal', 'tasks', 'staff',
                                    'procurement', 'drying', 'payroll', 'printable_forms',
                                    'dashboard', 'upload')
             ORDER BY 1",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        let mut rows = Vec::new();
        for table in tables {
            let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT count(*) FROM {table} WHERE company_id = $1"
            )))
            .bind(company_id)
            .fetch_one(pool)
            .await
            .unwrap();
            if count > 0 {
                rows.push((table, count));
            }
        }
        rows
    }

    #[sqlx::test]
    async fn a_company_purge_goes_from_the_request_to_the_zip_and_every_module_forgets_the_company(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let company_id: Uuid = company.parse().unwrap();
        let (_, _, me) = api.call("GET", "/me", Some(&token), None, None).await;
        let (status, _, body) = api
            .call(
                "POST",
                "/companies",
                Some(&token),
                None,
                Some(json!({
                    "name": "Fazenda Vizinha",
                    "document": "11.444.777/0001-61",
                    "kind": "farm"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let neighbor = body["data"]["id"].as_str().unwrap().to_string();
        let neighbor_id: Uuid = neighbor.parse().unwrap();
        for (company, name, document) in [
            (&company, "Parceiro da Boa Safra", "529.982.247-25"),
            (&neighbor, "Parceiro da Vizinha", "111.444.777-35"),
        ] {
            let (status, _, body) = api
                .call(
                    "POST",
                    "/partners",
                    Some(&token),
                    Some(company),
                    Some(json!({
                        "name": name,
                        "phone": "(14) 98888-7777",
                        "document": document,
                        "types": ["producer"]
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
        }
        let (status, _, worker) = api
            .call(
                "POST",
                "/partners",
                Some(&token),
                Some(&company),
                Some(json!({
                    "name": "Funcionário da Boa Safra",
                    "phone": "(14) 98888-6666",
                    "document": "123.456.789-09",
                    "types": ["employee"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{worker}");
        let (status, _, employee) = api
            .call(
                "POST",
                "/employees",
                Some(&token),
                Some(&company),
                Some(json!({
                    "partner_id": worker["data"]["id"],
                    "kind": "day_laborer",
                    "job_title": "Operador de secador",
                    "admitted_on": "2026-01-05"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{employee}");
        let created = [
            (
                "/products",
                json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }),
            ),
            (
                "/harvests",
                json!({ "name": "Soja 2026/27", "crop": "soybean", "starts_on": "2026-09-01", "ends_on": "2027-04-30" }),
            ),
            (
                "/scales",
                json!({ "name": "Balança da matriz", "responsible_user_id": me["data"]["id"] }),
            ),
            (
                "/accounts",
                json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-09-01" }),
            ),
            ("/areas", json!({ "name": "Barracão" })),
            ("/dryers", json!({ "name": "Secador 1" })),
            (
                "/purchase-requests",
                json!({ "item": "Lona", "quantity": "2", "unit": "unit", "requested_by": "Zé" }),
            ),
        ];
        for (path, body) in created {
            let (status, _, answer) = api
                .call("POST", path, Some(&token), Some(&company), Some(body))
                .await;
            assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
        }
        for owner in [company_id, neighbor_id] {
            sqlx::query(
                "INSERT INTO fiscal.profiles
                   (company_id, legal_name, state_registration, tax_regime, street, number, district,
                    city, city_code, state, zip, updated_at)
                 VALUES ($1, 'Razão social', '123456789', 'simples', 'Rua A', '1', 'Centro', 'Bauru',
                         '3506003', 'SP', '17010000', now())",
            )
            .bind(owner)
            .execute(&api.pool)
            .await
            .unwrap();
            let upload_id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO upload.sessions
                   (id, company_id, user_id, purpose, target_key, size_bytes, sha256, part_size,
                    parts_total, state, created_at, expires_at)
                 VALUES ($1, $2, $1, 'finance_document', $3, 1, $3, 1048576, 1, 'open', now(),
                         now() + interval '1 hour')",
            )
            .bind(upload_id)
            .bind(owner)
            .bind(&[1_u8; 32][..])
            .execute(&api.pool)
            .await
            .unwrap();
        }
        salaried_employee(&api, &token, &company, "111.444.777-35", Some(300_000)).await;
        let (status, _, rubrics) = api
            .call(
                "GET",
                "/payroll/rubrics",
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{rubrics}");
        for _ in 0..4 {
            api.dispatcher.deliver_pending().await;
        }
        let neighbor_rows = rows_of_company(&api.pool, neighbor_id).await;
        let own_rows = rows_of_company(&api.pool, company_id).await;
        assert!(
            own_rows
                .iter()
                .any(|(table, _)| table == "staff.salary_launches")
        );
        assert!(
            own_rows
                .iter()
                .any(|(table, _)| table == "finance.employee_payments")
        );
        assert!(own_rows.iter().any(|(table, _)| table == "party.partners"));
        assert!(own_rows.iter().any(|(table, _)| table == "upload.sessions"));
        assert!(
            own_rows
                .iter()
                .any(|(table, _)| table == "inventory.products")
        );
        assert!(own_rows.iter().any(|(table, _)| table == "weighing.scales"));
        assert!(
            own_rows
                .iter()
                .any(|(table, _)| table == "finance.accounts")
        );
        assert!(own_rows.iter().any(|(table, _)| table == "fiscal.profiles"));
        assert!(own_rows.iter().any(|(table, _)| table == "tasks.areas"));
        assert!(own_rows.iter().any(|(table, _)| table == "staff.employees"));
        assert!(own_rows.iter().any(|(table, _)| table == "drying.dryers"));
        assert!(
            own_rows
                .iter()
                .any(|(table, _)| table == "procurement.purchase_requests")
        );
        assert!(
            own_rows
                .iter()
                .any(|(table, _)| table == "payroll.cost_centers")
        );
        sqlx::query(
            "INSERT INTO outbox.events
               (id, event_type, payload, attempts, next_attempt_at, failed_at)
             SELECT gen_random_uuid(), queued.event_type,
                    jsonb_build_object('payload', jsonb_build_object('company_id', company_id)),
                    queued.attempts, now() + interval '1 day',
                    CASE WHEN queued.attempts = 10 THEN now() END
             FROM UNNEST($1::uuid[]) AS company_id
             CROSS JOIN (VALUES ('PurchaseApprovalRequested', 0), ('ProductPurged', 1),
                                ('ProductPurged', 10)) AS queued (event_type, attempts)",
        )
        .bind(vec![company_id, neighbor_id])
        .execute(&api.pool)
        .await
        .unwrap();

        let (status, _, requested) = api
            .call(
                "POST",
                "/company/purge",
                Some(&token),
                Some(&company),
                Some(json!({ "channel": "whatsapp" })),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{requested}");
        let code = code_in(api.sent_with("company_purge_code").await.last().unwrap());
        let (status, _, confirmed) = api
            .call(
                "POST",
                "/auth/company-purge-confirmations",
                Some(&token),
                None,
                Some(json!({ "purge_request_id": requested["data"]["id"], "code": code })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{confirmed}");
        api.dispatcher.deliver_pending().await;
        let (_, _, scheduled) = api
            .call("GET", "/company", Some(&token), Some(&company), None)
            .await;
        assert_eq!(scheduled["data"]["purge"]["status"], "scheduled");
        assert_eq!(api.sent_with("company_purge_scheduled").await.len(), 2);

        let (status, _, during) = api
            .call(
                "POST",
                "/partners",
                Some(&token),
                Some(&company),
                Some(json!({
                    "name": "Parceiro dos 24 horas",
                    "phone": "(14) 98888-1111",
                    "document": "390.533.447-05",
                    "types": ["customer"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{during}");

        sqlx::query(
            "UPDATE party.company_purge_requests SET purge_at = now() - interval '1 minute'
             WHERE status = 'scheduled'",
        )
        .execute(&api.pool)
        .await
        .unwrap();
        let started = party::start_scheduled_company_purges(api.pool.clone(), None)
            .await
            .unwrap();
        assert_eq!(started, 1);
        api.dispatcher.deliver_pending().await;
        let still_there: i64 =
            sqlx::query_scalar("SELECT count(*) FROM party.companies WHERE id = $1")
                .bind(company_id)
                .fetch_one(&api.pool)
                .await
                .unwrap();
        assert_eq!(
            still_there, 1,
            "the company stays until its export is ready"
        );
        let (_, _, before_export) = api
            .call("GET", "/company-exports", Some(&token), None, None)
            .await;
        assert_eq!(before_export["data"][0]["status"], "building");

        let built = data_export::build_company_exports(
            api.pool.clone(),
            None,
            Arc::new(crate::adapters::PartyCompanyDocument::new(api.pool.clone())),
            crate::adapters::company_data_sources(&api.pool),
            api.file_storage.clone(),
        )
        .await
        .unwrap();
        assert_eq!(built, 1);
        api.dispatcher.deliver_pending().await;

        assert!(rows_of_company(&api.pool, company_id).await.is_empty());
        assert_eq!(rows_of_company(&api.pool, neighbor_id).await, neighbor_rows);
        let queued: Vec<(bool, String, i32)> = sqlx::query_as(
            "SELECT payload -> 'payload' ->> 'company_id' = $1::text, event_type, attempts
             FROM outbox.events
             WHERE event_type IN ('PurchaseApprovalRequested', 'ProductPurged')
             ORDER BY 1, 2, 3",
        )
        .bind(company_id)
        .fetch_all(&api.pool)
        .await
        .unwrap();
        let queued: Vec<(bool, &str, i32)> = queued
            .iter()
            .map(|(own, event_type, attempts)| (*own, event_type.as_str(), *attempts))
            .collect();
        assert_eq!(
            queued,
            [
                (false, "ProductPurged", 1),
                (false, "ProductPurged", 10),
                (false, "PurchaseApprovalRequested", 0),
                (true, "ProductPurged", 1),
            ]
        );
        let (status, _, partners) = api
            .call("GET", "/partners", Some(&token), Some(&neighbor), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(partners["data"][0]["name"], "Parceiro da Vizinha");
        let (status, _, _) = api
            .call("GET", "/partners", Some(&token), Some(&company), None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let ready = api.sent_with("company_export_ready").await;
        assert_eq!(ready.len(), 2);
        assert!(api.sent_with("company_purged_notice").await.is_empty());

        let (status, _, exports) = api
            .call("GET", "/company-exports", Some(&token), None, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{exports}");
        assert_eq!(exports["meta"]["total"], 1);
        assert_eq!(exports["data"][0]["status"], "ready");
        assert_eq!(exports["data"][0]["company_name"], "Cerealista Boa Safra");
        let export_id = exports["data"][0]["id"].as_str().unwrap();
        let request = Request::builder()
            .uri(format!("/company-exports/{export_id}/download"))
            .header("cookie", format!("session={token}"))
            .body(Body::empty())
            .unwrap();
        let response = api.router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "application/zip");
        assert_eq!(response.headers()["cache-control"], "no-store");
        assert_eq!(
            response.headers().get_all("cache-control").iter().count(),
            1
        );
        assert_eq!(response.headers()["x-content-type-options"], "nosniff");
        assert_eq!(
            response.headers()["strict-transport-security"],
            "max-age=63072000; includeSubDomains"
        );
        assert_eq!(
            response.headers()["content-security-policy"],
            "default-src 'none'; frame-ancestors 'none'"
        );
        assert_eq!(
            response.headers()["cross-origin-resource-policy"],
            "same-site"
        );
        assert_eq!(response.headers().get_all("content-type").iter().count(), 1);
        assert_eq!(
            response
                .headers()
                .get_all("content-disposition")
                .iter()
                .count(),
            1
        );
        let disposition = response.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .to_string();
        assert!(
            disposition.starts_with("attachment; filename=\"Cerealista-Boa-Safra-11222333000181-"),
            "{disposition}"
        );
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&bytes[..2], b"PK");
        let entries = zip_entries(&bytes);
        let folders: Vec<&str> = entries
            .iter()
            .map(|entry| entry.split('/').next().unwrap())
            .fold(Vec::new(), |mut folders, folder| {
                if folders.last() != Some(&folder) {
                    folders.push(folder);
                }
                folders
            });
        assert_eq!(
            folders,
            [
                "companhia",
                "estoque",
                "balanca",
                "financeiro",
                "fiscal",
                "compras_internas",
                "tarefas",
                "funcionarios",
                "folha",
                "secagem",
                "formularios",
                "auditoria",
                "LEIA-ME.txt"
            ]
        );
        for file in [
            "companhia/parceiros.csv",
            "companhia/documentos_fiscais.csv",
            "estoque/produtos.csv",
            "estoque/safras.csv",
            "estoque/acoes_dividas_de_grao.csv",
            "balanca/balancas.csv",
            "financeiro/contas.csv",
            "fiscal/perfil_fiscal.csv",
            "fiscal/vigencias_das_regras_fiscais.csv",
            "tarefas/areas.csv",
            "funcionarios/funcionarios.csv",
            "compras_internas/pedidos_de_compra.csv",
            "secagem/secadores.csv",
        ] {
            assert!(entries.contains(&file.to_string()), "{file}");
        }
        assert!(entries.iter().any(|entry| {
            entry.starts_with("auditoria/alteracoes-") && entry.ends_with(".csv")
        }));
        assert_eq!(entries.last().map(String::as_str), Some("LEIA-ME.txt"));

        let request = Request::builder()
            .uri(format!("/company-exports/{export_id}/download"))
            .body(Body::empty())
            .unwrap();
        let anonymous = api.router.clone().oneshot(request).await.unwrap();
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test]
    async fn the_owners_of_the_purge_request_download_the_zip_and_one_added_later_does_not(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let ana = confirmed_user_ana(&api).await;
        let (status, _, body) = api
            .call(
                "POST",
                "/users",
                None,
                None,
                Some(json!({
                    "name": "Pedro",
                    "email": "pedro@example.com",
                    "phone": "(14) 97777-1111",
                    "document": "111.444.777-35",
                    "confirmation_channel": "email"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let pedro: Uuid = sqlx::query_scalar(
            "UPDATE party.users
             SET confirmed_at = now(), email_proven_at = now(), phone_proven_at = now()
             WHERE email = 'pedro@example.com' RETURNING id",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        let add_owner = async |contact: &str| {
            let (status, _, body) = api
                .call(
                    "POST",
                    "/members",
                    Some(&token),
                    Some(&company),
                    Some(json!({ "contact": contact, "role": "owner" })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
            body["data"]["id"].as_str().unwrap().to_string()
        };
        let ana_member = add_owner("ana@example.com").await;

        let (status, _, requested) = api
            .call(
                "POST",
                "/company/purge",
                Some(&token),
                Some(&company),
                Some(json!({ "channel": "whatsapp" })),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{requested}");
        let code = code_in(api.sent_with("company_purge_code").await.last().unwrap());
        let (status, _, confirmed) = api
            .call(
                "POST",
                "/auth/company-purge-confirmations",
                Some(&token),
                None,
                Some(json!({ "purge_request_id": requested["data"]["id"], "code": code })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{confirmed}");
        api.dispatcher.deliver_pending().await;

        let (status, _, body) = api
            .call(
                "DELETE",
                &format!("/members/{ana_member}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert!(status.is_success(), "{status} {body}");
        add_owner("pedro@example.com").await;

        sqlx::query(
            "UPDATE party.company_purge_requests SET purge_at = now() - interval '1 minute'
             WHERE status = 'scheduled'",
        )
        .execute(&api.pool)
        .await
        .unwrap();
        let started = party::start_scheduled_company_purges(api.pool.clone(), None)
            .await
            .unwrap();
        assert_eq!(started, 1);
        api.dispatcher.deliver_pending().await;
        let built = data_export::build_company_exports(
            api.pool.clone(),
            None,
            Arc::new(crate::adapters::PartyCompanyDocument::new(api.pool.clone())),
            crate::adapters::company_data_sources(&api.pool),
            api.file_storage.clone(),
        )
        .await
        .unwrap();
        assert_eq!(built, 1);

        let notices = api.sent_with("company_purged_notice").await;
        let mut told: Vec<&str> = notices
            .iter()
            .map(|message| message.destination.as_str())
            .collect();
        told.sort_unstable();
        assert_eq!(told, ["+5514999999999", "ana@example.com"]);

        let ana = session_of(&api.pool, ana).await;
        let pedro = session_of(&api.pool, pedro).await;
        let (_, _, exports) = api
            .call("GET", "/company-exports", Some(&ana), None, None)
            .await;
        assert_eq!(exports["meta"]["total"], 1, "{exports}");
        let download = format!(
            "/company-exports/{}/download",
            exports["data"][0]["id"].as_str().unwrap()
        );
        for owner in [&token, &ana] {
            let (status, headers, _) = api.call("GET", &download, Some(owner), None, None).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(headers["content-type"], "application/zip");
            assert_eq!(headers["cache-control"], "no-store");
        }
        let (_, _, exports) = api
            .call("GET", "/company-exports", Some(&pedro), None, None)
            .await;
        assert_eq!(exports["meta"]["total"], 0, "{exports}");
        let (status, _, _) = api.call("GET", &download, Some(&pedro), None, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    fn scale_ticket(
        scale_id: &str,
        external_id: &str,
        direction: &str,
        gross: i64,
        producer: (&str, &str),
        customer: Option<(&str, &str)>,
    ) -> Value {
        let weighed = (chrono::Utc::now() - chrono::TimeDelta::hours(2)).to_rfc3339();
        let mut participants = vec![
            json!({ "partner_type": "producer", "external_id": producer.0, "name": producer.1 }),
        ];
        if let Some((code, name)) = customer {
            participants
                .push(json!({ "partner_type": "customer", "external_id": code, "name": name }));
        }
        json!({
            "scale_id": scale_id,
            "external_id": external_id,
            "scale_code": format!("TK-{external_id}"),
            "direction": direction,
            "tare_weight_kg": 15000,
            "gross_weight_kg": gross,
            "first_weighing_at": weighed,
            "second_weighing_at": weighed,
            "tractor_plate": "ABC-1D23",
            "trailer_plates": ["DEF4G56"],
            "product": { "external_id": "3", "name": "SOJA" },
            "participants": participants,
            "discounts": []
        })
    }

    #[sqlx::test]
    async fn a_ticket_reaches_the_stock_and_finance_prices_the_purchase_and_the_sale_through_the_dispatcher(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let company_id: Uuid = company.parse().unwrap();
        let today = chrono::Utc::now()
            .with_timezone(&chrono_tz::America::Sao_Paulo)
            .date_naive();
        let post = |path: &'static str, body: Value| {
            let (api, token, company) = (&api, token.clone(), company.clone());
            async move {
                let (status, _, answer) = api
                    .call("POST", path, Some(&token), Some(&company), Some(body))
                    .await;
                assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
                answer["data"]["id"].as_str().unwrap().to_string()
            }
        };
        let (_, _, me) = api.call("GET", "/me", Some(&token), None, None).await;
        let producer = post("/partners", json!({ "name": "Produtor", "phone": "(14) 98888-7777", "document": "529.982.247-25", "types": ["producer"] })).await;
        let customer = post("/partners", json!({ "name": "Comprador", "phone": "(14) 98888-7778", "document": "111.444.777-35", "types": ["customer"] })).await;
        let carrier = post("/partners", json!({ "name": "Transportadora", "phone": "(14) 98888-7779", "document": "390.533.447-05", "types": ["carrier"] })).await;
        let soy = post("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" })).await;
        let harvest = post("/harvests", json!({ "name": "Soja atual", "crop": "soybean", "starts_on": (today - chrono::TimeDelta::days(30)).to_string(), "ends_on": (today + chrono::TimeDelta::days(200)).to_string() })).await;
        let scale = post(
            "/scales",
            json!({ "name": "Balança", "responsible_user_id": me["data"]["id"] }),
        )
        .await;
        post(
            "/board-prices",
            json!({ "product_id": soy, "price_per_sack": 13000 }),
        )
        .await;
        let (status, _, key) = api
            .call(
                "POST",
                "/integration-keys",
                Some(&token),
                Some(&company),
                Some(json!({ "name": "Automação", "permissions": ["ticket:create"] })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{key}");
        let bearer = format!("Bearer {}", key["key"].as_str().unwrap());

        let (status, _, inbound) = api
            .call(
                "POST",
                "/tickets",
                Some(&bearer),
                None,
                Some(scale_ticket(
                    &scale,
                    "9001",
                    "inbound",
                    55000,
                    ("15", "João"),
                    None,
                )),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{inbound}");
        let inbound_id = inbound["data"]["id"].as_str().unwrap().to_string();
        assert_eq!(inbound["data"]["stock_status"], "awaiting_links");
        for (path, body) in [
            (
                format!(
                    "/product-aliases/{}",
                    inbound["data"]["product"]["alias_id"].as_str().unwrap()
                ),
                json!({ "product_id": soy }),
            ),
            (
                format!(
                    "/participant-aliases/{}",
                    inbound["data"]["participants"][0]["alias_id"]
                        .as_str()
                        .unwrap()
                ),
                json!({ "partner_id": producer }),
            ),
        ] {
            let (status, _, answer) = api
                .call("PATCH", &path, Some(&token), Some(&company), Some(body))
                .await;
            assert_eq!(status, StatusCode::OK, "{answer}");
        }
        assert_eq!(
            weighing::request_ticket_stock(
                api.pool.clone(),
                closed_months(&api.pool),
                note_supplies(&api.pool),
                None
            )
            .await
            .unwrap(),
            1
        );
        api.dispatcher.deliver_pending().await;
        let (_, _, posted) = api
            .call(
                "GET",
                &format!("/tickets/{inbound_id}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(posted["data"]["stock_status"], "posted", "{posted}");
        let (_, _, balances) = api
            .call("GET", "/stock-balances", Some(&token), Some(&company), None)
            .await;
        assert_eq!(balances["data"][0]["owner_id"], producer);
        assert_eq!(balances["data"][0]["quantity"], 40_000_000);

        let (status, _, purchase) = api
            .call("POST", "/purchases", Some(&token), Some(&company), Some(json!({ "producer_id": producer, "product_id": soy, "quantity": 30_000_000, "purchased_on": today.to_string(), "harvest_id": harvest })))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{purchase}");
        let purchase_id = purchase["data"]["id"].as_str().unwrap().to_string();
        api.dispatcher.deliver_pending().await;
        let (status, _, priced) = api
            .call(
                "PATCH",
                &format!("/purchases/{purchase_id}"),
                Some(&token),
                Some(&company),
                Some(json!({ "spot_price": {} })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{priced}");
        assert_eq!(priced["data"]["status"], "priced");
        assert_eq!(priced["data"]["title_amount"], 6_500_000);
        assert!(priced["data"]["stock_movement_id"].is_string(), "{priced}");

        let (status, _, outbound) = api
            .call(
                "POST",
                "/tickets",
                Some(&bearer),
                None,
                Some(scale_ticket(
                    &scale,
                    "9002",
                    "outbound",
                    25000,
                    ("0", "Estoque da companhia"),
                    Some(("20", "Comprador")),
                )),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{outbound}");
        let outbound_id = outbound["data"]["id"].as_str().unwrap().to_string();
        for (path, body) in [
            (
                format!(
                    "/participant-aliases/{}",
                    outbound["data"]["participants"][0]["alias_id"]
                        .as_str()
                        .unwrap()
                ),
                json!({ "own_stock": true }),
            ),
            (
                format!(
                    "/participant-aliases/{}",
                    outbound["data"]["participants"][1]["alias_id"]
                        .as_str()
                        .unwrap()
                ),
                json!({ "partner_id": customer }),
            ),
        ] {
            let (status, _, answer) = api
                .call("PATCH", &path, Some(&token), Some(&company), Some(body))
                .await;
            assert_eq!(status, StatusCode::OK, "{answer}");
        }
        assert_eq!(
            weighing::request_ticket_stock(
                api.pool.clone(),
                closed_months(&api.pool),
                note_supplies(&api.pool),
                None
            )
            .await
            .unwrap(),
            1
        );
        api.dispatcher.deliver_pending().await;
        let (_, _, sales) = api
            .call(
                "GET",
                &format!("/sales?ticket_id={outbound_id}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(sales["data"][0]["status"], "pending", "{sales}");
        assert_eq!(sales["data"][0]["buyer_id"], customer);
        let sale_id: Uuid = sales["data"][0]["id"].as_str().unwrap().parse().unwrap();
        let (status, _, sale) = api
            .call(
                "PATCH",
                &format!("/sales/{sale_id}"),
                Some(&token),
                Some(&company),
                Some(json!({ "price_per_sack": 14000 })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{sale}");
        assert_eq!(sale["data"]["status"], "priced");
        assert_eq!(sale["data"]["title_amount"], 2_333_333);
        let freight = post("/freights", json!({ "ticket_id": outbound_id, "terms": "cif", "carrier_id": carrier, "payment": { "method": "fixed", "rate": 150_000, "due_on": (today + chrono::TimeDelta::days(15)).to_string() } })).await;

        let finance_directory = crate::adapters::FinanceOperationDirectory::new(api.pool.clone());
        let sales = fiscal::FinanceDirectory::sales(
            &finance_directory,
            company_id,
            &[sale_id, Uuid::now_v7()],
        )
        .await
        .unwrap();
        assert_eq!(sales.len(), 1);
        let info = &sales[0];
        assert_eq!(info.status, "priced");
        assert!(info.fully_priced && info.is_priced());
        assert_eq!(info.buyer_id, Some(customer.parse().unwrap()));
        assert_eq!(info.ticket_id, Some(outbound_id.parse().unwrap()));
        assert_eq!(info.quantity, 10_000_000);
        assert_eq!(info.value, 2_333_333);
        assert_eq!(info.items.len(), 1);
        assert_eq!(info.installments.len(), 1);
        assert_eq!(info.installments[0].amount, 2_333_333);
        assert_eq!(
            info.freight,
            Some(fiscal::FreightInfo {
                terms: fiscal::FreightTerms::Cif,
                carrier_id: carrier.parse().unwrap()
            })
        );
        for (kind, id) in [
            (fiscal::OperationKind::Sale, sale_id),
            (
                fiscal::OperationKind::Purchase,
                purchase_id.parse().unwrap(),
            ),
            (fiscal::OperationKind::Freight, freight.parse().unwrap()),
        ] {
            assert_eq!(
                fiscal::FinanceDirectory::operation_ids(
                    &finance_directory,
                    company_id,
                    kind,
                    &[id, Uuid::now_v7()]
                )
                .await
                .unwrap(),
                [id]
            );
        }
        let tickets = crate::adapters::WeighingTicketDirectory::new(api.pool.clone());
        let for_finance =
            finance::TicketDirectory::find(&tickets, company_id, &[outbound_id.parse().unwrap()])
                .await
                .unwrap();
        assert_eq!(for_finance[0].direction, finance::TicketDirection::Outbound);
        assert_eq!(for_finance[0].scale_code, "TK-9002");
        assert_eq!(for_finance[0].net_weight_kg, 10_000);
        let for_fiscal =
            fiscal::TicketDirectory::find(&tickets, company_id, &[outbound_id.parse().unwrap()])
                .await
                .unwrap();
        assert_eq!(for_fiscal[0].plates, ["ABC1D23", "DEF4G56"]);

        let (status, _, body) = api
            .call("GET", "/invoices", Some(&token), Some(&company), None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    }

    struct NegativeStockWorld<'a> {
        api: &'a Running,
        token: String,
        company: String,
        bearer: String,
        scale: String,
        soy: String,
        harvest: String,
        product_linked: std::cell::Cell<bool>,
    }

    impl<'a> NegativeStockWorld<'a> {
        async fn new(api: &'a Running) -> Self {
            let token = api.sign_up_and_log_in().await;
            let company = api.company_of(&token).await;
            Self::of(api, token, company).await
        }

        async fn of(api: &'a Running, token: String, company: String) -> Self {
            let today = chrono::Utc::now()
                .with_timezone(&chrono_tz::America::Sao_Paulo)
                .date_naive();
            let (_, _, me) = api.call("GET", "/me", Some(&token), None, None).await;
            let mut world = Self {
                api,
                token,
                company,
                bearer: String::new(),
                scale: String::new(),
                soy: String::new(),
                harvest: String::new(),
                product_linked: std::cell::Cell::new(false),
            };
            world.soy = world
                .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
                .await;
            world.harvest = world
                .created("/harvests", json!({ "name": "Soja atual", "crop": "soybean", "starts_on": (today - chrono::TimeDelta::days(30)).to_string(), "ends_on": (today + chrono::TimeDelta::days(200)).to_string() }))
                .await;
            world.scale = world
                .created(
                    "/scales",
                    json!({ "name": "Balança", "responsible_user_id": me["data"]["id"] }),
                )
                .await;
            world
                .created(
                    "/board-prices",
                    json!({ "product_id": world.soy, "price_per_sack": 13000 }),
                )
                .await;
            let (status, key) = world
                .call(
                    "POST",
                    "/integration-keys",
                    Some(json!({ "name": "Automação", "permissions": ["ticket:create"] })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{key}");
            world.bearer = format!("Bearer {}", key["key"].as_str().unwrap());
            world
        }

        async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
            let (status, _, answer) = self
                .api
                .call(method, path, Some(&self.token), Some(&self.company), body)
                .await;
            (status, answer)
        }

        async fn created(&self, path: &str, body: Value) -> String {
            let (status, answer) = self.call("POST", path, Some(body)).await;
            assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
            answer["data"]["id"].as_str().unwrap().to_string()
        }

        async fn producer(&self, name: &str, phone: &str, document: &str) -> String {
            self.created(
                "/partners",
                json!({ "name": name, "phone": phone, "document": document, "types": ["producer"] }),
            )
            .await
        }

        async fn ticket(
            &self,
            external_id: &str,
            direction: &str,
            gross: i64,
            producer: (&str, &str, &str),
        ) -> String {
            let (status, _, ticket) = self
                .api
                .call(
                    "POST",
                    "/tickets",
                    Some(&self.bearer),
                    None,
                    Some(scale_ticket(
                        &self.scale,
                        external_id,
                        direction,
                        gross,
                        (producer.0, producer.1),
                        None,
                    )),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{ticket}");
            let mut links = vec![(
                format!(
                    "/participant-aliases/{}",
                    ticket["data"]["participants"][0]["alias_id"]
                        .as_str()
                        .unwrap()
                ),
                json!({ "partner_id": producer.2 }),
            )];
            if !self.product_linked.replace(true) {
                links.push((
                    format!(
                        "/product-aliases/{}",
                        ticket["data"]["product"]["alias_id"].as_str().unwrap()
                    ),
                    json!({ "product_id": self.soy }),
                ));
            }
            if ticket["data"]["stock_status"] != "awaiting_links" {
                links.clear();
            }
            for (path, body) in links {
                let (status, answer) = self.call("PATCH", &path, Some(body)).await;
                assert_eq!(status, StatusCode::OK, "{answer}");
            }
            ticket["data"]["id"].as_str().unwrap().to_string()
        }

        async fn to_stock(&self) {
            weighing::request_ticket_stock(
                self.api.pool.clone(),
                closed_months(&self.api.pool),
                note_supplies(&self.api.pool),
                None,
            )
            .await
            .unwrap();
            self.api.dispatcher.deliver_pending().await;
        }

        async fn get(&self, path: &str) -> Value {
            let (status, answer) = self.call("GET", path, None).await;
            assert_eq!(status, StatusCode::OK, "{path} {answer}");
            answer
        }

        async fn balance_of(&self, owner: Option<&str>) -> i64 {
            let path = match owner {
                Some(owner) => format!(
                    "/stock-balances?owner_id={owner}&harvest_id={}&include_zero=true",
                    self.harvest
                ),
                None => format!(
                    "/stock-balances?company_stock=true&harvest_id={}&include_zero=true",
                    self.harvest
                ),
            };
            let balances = self.get(&path).await;
            balances["data"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|balance| balance["product_id"] == self.soy.as_str())
                .map(|balance| balance["quantity"].as_i64().unwrap())
                .sum()
        }

        async fn position(&self) -> Value {
            let position = self
                .get(&format!(
                    "/finance/reports/harvest-position?harvest_id={}",
                    self.harvest
                ))
                .await;
            position["data"]["products"]
                .as_array()
                .unwrap()
                .iter()
                .find(|product| product["product_id"] == self.soy.as_str())
                .cloned()
                .unwrap_or_else(|| panic!("{position}"))
        }

        fn transfer(
            &self,
            purpose: &str,
            from: Option<&str>,
            to: Option<&str>,
            quantity: i64,
        ) -> Value {
            json!({
                "kind": "transfer",
                "transfer_purpose": purpose,
                "confirm_negative_balance": true,
                "lines": [
                    { "product_id": self.soy, "owner_id": from, "harvest_id": self.harvest, "quantity": quantity },
                    { "product_id": self.soy, "owner_id": to, "harvest_id": self.harvest, "quantity": quantity }
                ]
            })
        }
    }

    #[sqlx::test]
    async fn a_producer_negative_on_a_ticket_sells_nothing_and_is_covered_by_a_correction_and_a_sale(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let world = NegativeStockWorld::new(&api).await;
        let joao = world
            .producer("João", "(14) 98888-7777", "529.982.247-25")
            .await;
        let maria = world
            .producer("Maria", "(14) 98888-7778", "111.444.777-35")
            .await;
        world
            .ticket("9101", "inbound", 55_000, ("15", "João", &joao))
            .await;
        let maria_in = world
            .ticket("9102", "inbound", 35_000, ("16", "Maria", &maria))
            .await;
        world.to_stock().await;
        assert_eq!(world.balance_of(Some(&joao)).await, 40_000_000);
        assert_eq!(world.balance_of(Some(&maria)).await, 20_000_000);

        let joao_out = world
            .ticket("9103", "outbound", 65_000, ("15", "João", &joao))
            .await;
        world.to_stock().await;

        let ticket = world.get(&format!("/tickets/{joao_out}")).await;
        assert_eq!(ticket["data"]["stock_status"], "posted", "{ticket}");
        assert!(ticket["data"]["stock_rejection"].is_null());
        let fact = &ticket["data"]["stock_negative_balance"];
        assert_eq!(fact["harvest_id"], world.harvest.as_str());
        assert_eq!(fact["harvest_name"], "Soja atual");
        assert_eq!(
            fact["quantity_kg"]
                .as_str()
                .unwrap()
                .parse::<f64>()
                .unwrap(),
            -10_000.0,
            "{fact}"
        );
        let flagged = world.get("/tickets?negative_balance=true").await;
        assert_eq!(flagged["meta"]["total"], 1);
        assert_eq!(flagged["data"][0]["id"], joao_out.as_str());
        let negatives = world.get("/stock-balances?negative=true").await;
        assert_eq!(negatives["meta"]["total"], 1, "{negatives}");
        assert_eq!(negatives["data"][0]["owner_id"], joao.as_str());
        assert_eq!(negatives["data"][0]["quantity"], -10_000_000);
        assert_eq!(negatives["data"][0]["negative"], true);
        let position = world.position().await;
        assert_eq!(position["owing_total"], -10_000_000, "{position}");
        assert_eq!(position["third_party_total"], 20_000_000, "{position}");
        assert_eq!(position["silo_total"], 10_000_000, "{position}");
        assert!(
            position["owners"]
                .as_array()
                .unwrap()
                .iter()
                .any(|owner| owner["owner_id"] == joao.as_str() && owner["quantity"] == -10_000_000),
            "{position}"
        );

        let purchase = |producer: &str, confirm: bool| json!({ "producer_id": producer, "product_id": world.soy, "quantity": 5_000_000, "purchased_on": chrono::Utc::now().with_timezone(&chrono_tz::America::Sao_Paulo).date_naive().to_string(), "harvest_id": world.harvest, "confirm_negative_balance": confirm });
        for confirm in [false, true] {
            let (status, refused) = world
                .call("POST", "/purchases", Some(purchase(&joao, confirm)))
                .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
            assert_eq!(refused["error"]["code"], "purchase_above_balance");
        }
        let none = world.get(&format!("/purchases?producer_id={joao}")).await;
        assert_eq!(none["meta"]["total"], 0, "{none}");
        let (status, bought) = world
            .call("POST", "/purchases", Some(purchase(&maria, false)))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{bought}");
        api.dispatcher.deliver_pending().await;
        let stored = world
            .get(&format!(
                "/purchases/{}",
                bought["data"]["id"].as_str().unwrap()
            ))
            .await;
        assert_ne!(stored["data"]["status"], "canceled", "{stored}");
        assert!(stored["data"]["stock_movement_id"].is_string(), "{stored}");
        assert!(stored["data"]["rejection_code"].is_null(), "{stored}");
        assert_eq!(world.balance_of(Some(&joao)).await, -10_000_000);
        assert_eq!(world.balance_of(Some(&maria)).await, 15_000_000);
        assert_eq!(world.balance_of(None).await, 5_000_000);
        assert_eq!(world.position().await["owing_total"], -10_000_000);

        let (status, from_negative) = world
            .call(
                "POST",
                "/movements",
                Some({
                    let mut correction =
                        world.transfer("correction", Some(&joao), Some(&maria), 1_000_000);
                    correction["confirm_negative_balance"] = json!(false);
                    correction
                }),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{from_negative}");
        assert_eq!(
            from_negative["error"]["code"],
            "negative_balance_unconfirmed"
        );
        let (status, loss) = world
            .call(
                "POST",
                "/movements",
                Some(json!({ "kind": "loss", "reason": "Quebra", "confirm_negative_balance": true, "lines": [{ "product_id": world.soy, "owner_id": joao, "harvest_id": world.harvest, "quantity": 1_000_000 }] })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{loss}");
        assert_eq!(loss["error"]["code"], "insufficient_stock");
        assert_eq!(world.balance_of(Some(&joao)).await, -10_000_000);

        world
            .created(
                "/movements",
                world.transfer("correction", Some(&maria), Some(&joao), 5_000_000),
            )
            .await;
        assert_eq!(world.balance_of(Some(&joao)).await, -5_000_000);
        assert_eq!(world.balance_of(Some(&maria)).await, 10_000_000);

        let (status, reverting) = world
            .call(
                "POST",
                &format!("/tickets/{maria_in}/revert"),
                Some(json!({ "reason": "Peso errado" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{reverting}");
        api.dispatcher.deliver_pending().await;
        let maria_ticket = world.get(&format!("/tickets/{maria_in}")).await;
        assert_eq!(
            maria_ticket["data"]["stock_status"], "posted",
            "{maria_ticket}"
        );
        assert_eq!(
            maria_ticket["data"]["stock_rejection"],
            "insufficient_stock"
        );
        assert_eq!(world.balance_of(Some(&maria)).await, 10_000_000);

        world
            .created(
                "/movements",
                world.transfer("sale", None, Some(&joao), 5_000_000),
            )
            .await;
        assert_eq!(world.balance_of(Some(&joao)).await, 0);
        assert_eq!(world.balance_of(None).await, 0);
        assert_eq!(
            world.get("/stock-balances?negative=true").await["meta"]["total"],
            0
        );
        assert_eq!(world.position().await["owing_total"], 0);
        let ticket = world.get(&format!("/tickets/{joao_out}")).await;
        assert_eq!(ticket["data"]["stock_status"], "posted");
        assert!(ticket["data"]["stock_negative_balance"].is_object());
    }

    #[sqlx::test]
    async fn a_producer_ticket_refused_before_the_rule_is_reposted_once_even_in_a_closed_harvest(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let world = NegativeStockWorld::new(&api).await;
        let joao = world
            .producer("João", "(14) 98888-7777", "529.982.247-25")
            .await;
        let (status, closing) = world
            .call(
                "POST",
                "/harvest-closings",
                Some(json!({ "harvest_id": world.harvest })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{closing}");
        let refused = world
            .ticket("9201", "outbound", 25_000, ("15", "João", &joao))
            .await;
        sqlx::query(
            "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
               stock_rejection = 'insufficient_stock', repost_due = true
             WHERE ticket_id = $1",
        )
        .bind(refused.parse::<Uuid>().unwrap())
        .execute(&api.pool)
        .await
        .unwrap();
        assert_eq!(
            weighing::request_ticket_stock(
                api.pool.clone(),
                closed_months(&api.pool),
                note_supplies(&api.pool),
                None
            )
            .await
            .unwrap(),
            0
        );

        let reposted = weighing::repost_due_tickets(
            api.pool.clone(),
            closed_months(&api.pool),
            note_supplies(&api.pool),
            None,
        )
        .await
        .unwrap();
        api.dispatcher.deliver_pending().await;
        let again = weighing::repost_due_tickets(
            api.pool.clone(),
            closed_months(&api.pool),
            note_supplies(&api.pool),
            None,
        )
        .await
        .unwrap();
        api.dispatcher.deliver_pending().await;

        assert_eq!((reposted, again), (1, 0));
        let ticket = world.get(&format!("/tickets/{refused}")).await;
        assert_eq!(ticket["data"]["stock_status"], "posted", "{ticket}");
        assert!(ticket["data"]["stock_rejection"].is_null());
        assert_eq!(
            ticket["data"]["stock_negative_balance"]["harvest_id"],
            world.harvest.as_str()
        );
        assert_eq!(
            ticket["data"]["stock_negative_balance"]["quantity_kg"]
                .as_str()
                .unwrap()
                .parse::<f64>()
                .unwrap(),
            -10_000.0
        );
        assert_eq!(world.balance_of(Some(&joao)).await, -10_000_000);
        let movements: i64 =
            sqlx::query_scalar("SELECT count(*) FROM inventory.movements WHERE origin_id = $1")
                .bind(refused.parse::<Uuid>().unwrap())
                .fetch_one(&api.pool)
                .await
                .unwrap();
        assert_eq!(movements, 1);
        let flagged: i64 =
            sqlx::query_scalar("SELECT count(*) FROM weighing.ticket_stock WHERE repost_due")
                .fetch_one(&api.pool)
                .await
                .unwrap();
        assert_eq!(flagged, 0);
        let closing_id = closing["data"]["id"].as_str().unwrap();
        let kept = world.get(&format!("/harvest-closings/{closing_id}")).await;
        assert_eq!(kept["data"]["status"], "closed", "{kept}");
    }

    mod grain_debt_charge_retries;
    mod manual_reversal;
    mod negative_manual;
    mod purchase_request_expense;
    mod qa_h4_purchase_confirm;
    mod qa_manual_reversal;
    mod qa_negative_manual;
    mod qa_negative_manual_s2;
    mod qa_negstock;
    mod undo_used_entry;
    mod undo_with_money;
    mod withdrawal_fee;

    fn code_in(message: &notification::Message) -> String {
        message
            .body
            .split_whitespace()
            .find(|word| word.len() == 6 && word.bytes().all(|byte| byte.is_ascii_digit()))
            .unwrap()
            .to_string()
    }

    async fn log_in_by_phone(api: &Running) -> String {
        let (status, _, _) = api
            .call(
                "POST",
                "/auth/codes",
                None,
                None,
                Some(json!({ "contact": "(14) 95555-5555" })),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let code = code_in(api.sent_with("login_code").await.last().unwrap());
        let (status, headers, body) = api
            .call(
                "POST",
                "/auth/sessions",
                None,
                None,
                Some(json!({ "contact": "(14) 95555-5555", "code": code })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        session_cookie(&headers)
    }

    async fn ask_contact_change(api: &Running, token: &str, body: Value) -> Value {
        let stale_company = Uuid::now_v7().to_string();
        let (status, _, answer) = api
            .call(
                "POST",
                "/me/contact-changes",
                Some(token),
                Some(&stale_company),
                Some(body),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{answer}");
        answer
    }

    async fn confirm_contact_change(
        api: &Running,
        token: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let (status, _, answer) = api
            .call(
                "POST",
                "/auth/contact-changes",
                Some(token),
                None,
                Some(body),
            )
            .await;
        (status, answer)
    }

    async fn email_of_me(api: &Running, token: &str) -> Value {
        api.dispatcher.deliver_pending().await;
        let (status, _, me) = api.call("GET", "/me", Some(token), None, None).await;
        assert_eq!(status, StatusCode::OK, "{me}");
        me["data"]["email"].clone()
    }

    #[sqlx::test]
    async fn ac1_ac5_ac10_an_email_change_takes_effect_only_after_the_code_sent_to_it(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let other_device = log_in_by_phone(&api).await;

        let pending =
            ask_contact_change(&api, &token, json!({ "email": "nova@example.com" })).await;

        assert_eq!(pending["data"]["channel"], "email");
        assert_eq!(pending["data"]["destination"], "nova@example.com");
        assert_eq!(email_of_me(&api, &token).await, "dora@example.com");
        let sent = api.sent_with("contact_change_code").await;
        assert_eq!(sent.len(), 1);
        let code = code_in(&sent[0]);
        assert_eq!(sent[0].channel.as_str(), "email");
        assert_eq!(sent[0].destination, "nova@example.com");
        assert_eq!(
            sent[0].subject.as_deref(),
            Some(format!("Confirme seu novo e-mail: {code}").as_str())
        );

        let (status, confirmed) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "nova@example.com", "code": code }),
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{confirmed}");
        assert_eq!(email_of_me(&api, &token).await, "nova@example.com");
        let (ended, _, _) = api
            .call("GET", "/me", Some(&other_device), None, None)
            .await;
        assert_eq!(ended, StatusCode::UNAUTHORIZED);
        let pending_changes: i64 = sqlx::query_scalar("SELECT count(*) FROM party.contact_changes")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(pending_changes, 0);

        sqlx::query("UPDATE auth.login_codes SET created_at = created_at - interval '2 minutes'")
            .execute(&api.pool)
            .await
            .unwrap();
        let logins_before = api.sent_with("login_code").await.len();
        for contact in ["nova@example.com", "dora@example.com"] {
            let (status, _, body) = api
                .call(
                    "POST",
                    "/auth/codes",
                    None,
                    None,
                    Some(json!({ "contact": contact })),
                )
                .await;
            assert_eq!(status, StatusCode::ACCEPTED);
            assert_eq!(body, json!({ "data": { "status": "accepted" } }));
        }
        let logins = api.sent_with("login_code").await;
        assert_eq!(logins.len(), logins_before + 1);
        assert_eq!(logins.last().unwrap().destination, "nova@example.com");
    }

    #[sqlx::test]
    async fn ac11_the_request_the_confirmation_and_the_change_are_audited_without_the_code(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        ask_contact_change(&api, &token, json!({ "email": "nova@example.com" })).await;
        let code = code_in(&api.sent_with("contact_change_code").await[0]);
        let (status, _) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "nova@example.com", "code": code }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        api.dispatcher.deliver_pending().await;
        api.dispatcher.deliver_pending().await;

        let records: Vec<Value> = sqlx::query_scalar(
            "SELECT jsonb_build_object(
                      'action', action, 'company_id', company_id, 'before', before,
                      'after', after, 'personal_fields', to_jsonb(personal_fields),
                      'subject_ids', to_jsonb(subject_ids))
             FROM audit.change_records
             WHERE action IN ('party.contact_change.register',
                              'auth.login_code.confirm_contact_change',
                              'party.user.change_contact')
             ORDER BY occurred_at, id",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();
        let actions: Vec<&str> = records
            .iter()
            .map(|record| record["action"].as_str().unwrap())
            .collect();
        assert_eq!(
            actions,
            [
                "party.contact_change.register",
                "auth.login_code.confirm_contact_change",
                "party.user.change_contact",
            ]
        );
        assert_eq!(records[0]["after"]["destination"], "nova@example.com");
        assert_eq!(records[0]["personal_fields"], json!(["/destination"]));
        assert_eq!(records[1]["after"]["destination"], "nova@example.com");
        assert_eq!(records[1]["personal_fields"], json!(["/destination"]));
        assert_eq!(records[2]["before"]["email"], "dora@example.com");
        assert_eq!(records[2]["after"]["email"], "nova@example.com");
        assert_eq!(
            records[2]["personal_fields"],
            json!(["/name", "/email", "/phone", "/document"])
        );
        let user_id = records[2]["subject_ids"][0].clone();
        for record in &records {
            assert_eq!(record["company_id"], Value::Null);
            assert_eq!(record["subject_ids"], json!([user_id]));
        }
        let audited: Vec<String> = sqlx::query_scalar(
            "SELECT row_to_json(r)::text FROM audit.change_records r
             UNION ALL SELECT row_to_json(r)::text FROM audit.request_records r
             UNION ALL SELECT row_to_json(d)::text FROM notification.deliveries d",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();
        for text in audited {
            assert!(!text.contains(&code), "{text}");
        }
    }

    #[sqlx::test]
    async fn ac2_a_new_phone_gets_its_code_by_whatsapp(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        let pending = ask_contact_change(&api, &token, json!({ "phone": "(14) 97777-6666" })).await;

        assert_eq!(pending["data"]["channel"], "whatsapp");
        assert_eq!(pending["data"]["destination"], "+5514977776666");
        let sent = api.sent_with("contact_change_code").await;
        assert_eq!(sent.len(), 1);
        let code = code_in(&sent[0]);
        assert_eq!(sent[0].channel.as_str(), "whatsapp");
        assert_eq!(sent[0].destination, "+5514977776666");
        assert_eq!(
            sent[0].body,
            format!(
                "{code} é o seu código para confirmar este número na sua conta do Safra. Vale por 10 minutos. Não compartilhe este código."
            )
        );
        let (status, _) = confirm_contact_change(
            &api,
            &token,
            json!({ "phone": "(14) 97777-6666", "code": code }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        api.dispatcher.deliver_pending().await;
        let (_, _, me) = api.call("GET", "/me", Some(&token), None, None).await;
        assert_eq!(me["data"]["phone"], "+5514977776666");
        assert_eq!(me["data"]["email"], "dora@example.com");
    }

    #[sqlx::test]
    async fn every_code_request_has_the_same_status_body_and_headers(pool: PgPool) {
        let api = Running::start(pool).await;
        api.sign_up_and_log_in().await;
        sqlx::query("UPDATE auth.login_codes SET created_at = created_at - interval '5 minutes'")
            .execute(&api.pool)
            .await
            .unwrap();
        let requested = async |contact: &str| {
            let (status, mut headers, body) = api
                .call(
                    "POST",
                    "/auth/codes",
                    None,
                    None,
                    Some(json!({ "contact": contact })),
                )
                .await;
            assert!(headers.remove("x-request-id").is_some());
            (status, headers, body)
        };

        let unknown = requested("ninguem@example.com").await;
        let sent = requested("dora@example.com").await;
        let limited = requested("dora@example.com").await;
        let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.login_codes")
            .fetch_one(&api.pool)
            .await
            .unwrap();

        assert_eq!(unknown.0, StatusCode::ACCEPTED);
        assert_eq!(codes, 2);
        assert_eq!(unknown, sent);
        assert_eq!(unknown, limited);
    }

    #[sqlx::test]
    async fn every_refused_login_has_the_same_status_body_and_headers(pool: PgPool) {
        let api = Running::start(pool).await;
        api.sign_up_and_log_in().await;
        sqlx::query("UPDATE auth.login_codes SET created_at = created_at - interval '5 minutes'")
            .execute(&api.pool)
            .await
            .unwrap();
        let (status, _, _) = api
            .call(
                "POST",
                "/auth/codes",
                None,
                None,
                Some(json!({ "contact": "dora@example.com" })),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let sent = api.sent_code().await;
        let wrong_code = if sent == "000000" { "111111" } else { "000000" };
        let refused = async |contact: &str, code: &str| {
            let (status, mut headers, body) = api
                .call(
                    "POST",
                    "/auth/sessions",
                    None,
                    None,
                    Some(json!({ "contact": contact, "code": code })),
                )
                .await;
            assert!(headers.remove("x-request-id").is_some());
            (status, headers, body)
        };

        sqlx::query("UPDATE party.users SET phone_proven_at = NULL")
            .execute(&api.pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM auth.login_code_attempts")
            .execute(&api.pool)
            .await
            .unwrap();

        let unknown = refused("ninguem@example.com", wrong_code).await;
        let unproven = refused("(14) 95555-5555", wrong_code).await;
        let wrong = refused("dora@example.com", wrong_code).await;
        let tries: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.login_code_attempts")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO auth.login_code_attempts (id, user_id, login_code_id, attempted_at) \
             SELECT gen_random_uuid(), user_id, login_code_id, attempted_at \
             FROM (SELECT * FROM auth.login_code_attempts LIMIT 1) tried, generate_series(1, 20)",
        )
        .execute(&api.pool)
        .await
        .unwrap();
        let capped = refused("dora@example.com", &sent).await;

        assert_eq!(unknown.0, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(unknown.2["error"]["code"], "invalid_code");
        assert_eq!(tries, 1);
        assert_eq!(unknown, unproven);
        assert_eq!(unknown, wrong);
        assert_eq!(unknown, capped);
    }

    #[sqlx::test]
    async fn ac18_to_ac23_an_unproven_phone_logs_nobody_in_until_a_whatsapp_code_proves_it(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let sign_up = |name: &str, email: &str, phone: &str, document: &str| {
            json!({
                "name": name, "email": email, "phone": phone, "document": document,
                "confirmation_channel": "email"
            })
        };
        let (status, _, _) = api
            .call(
                "POST",
                "/users",
                None,
                None,
                Some(sign_up(
                    "Maria",
                    "maria@example.com",
                    "(14) 98888-7777",
                    "390.533.447-05",
                )),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let code = api.sent_code().await;
        let (status, headers, body) = api
            .call(
                "POST",
                "/auth/sessions",
                None,
                None,
                Some(json!({ "contact": "maria@example.com", "code": code })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let token = session_cookie(&headers);
        let (_, _, me) = api.call("GET", "/me", Some(&token), None, None).await;
        assert_eq!(me["data"]["phone"], "+5514988887777");
        assert_eq!(me["data"]["phone_proven"], false);

        let sent_before = api.sent_with("login_code").await.len();
        let (known, _, known_body) = api
            .call(
                "POST",
                "/auth/codes",
                None,
                None,
                Some(json!({ "contact": "(14) 98888-7777" })),
            )
            .await;
        let (unknown, _, unknown_body) = api
            .call(
                "POST",
                "/auth/codes",
                None,
                None,
                Some(json!({ "contact": "(14) 91111-2222" })),
            )
            .await;
        assert_eq!(known, StatusCode::ACCEPTED, "{known_body}");
        assert_eq!(unknown, StatusCode::ACCEPTED);
        assert_eq!(known_body, unknown_body);
        assert_eq!(api.sent_with("login_code").await.len(), sent_before);
        let (status, _, refused) = api
            .call(
                "POST",
                "/auth/sessions",
                None,
                None,
                Some(json!({ "contact": "(14) 98888-7777", "code": "123456" })),
            )
            .await;
        let (unknown_status, _, unknown_refused) = api
            .call(
                "POST",
                "/auth/sessions",
                None,
                None,
                Some(json!({ "contact": "(14) 91111-2222", "code": "123456" })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(status, unknown_status);
        assert_eq!(refused, unknown_refused);
        assert_eq!(refused["error"]["code"], "invalid_code");

        sqlx::query("UPDATE auth.login_codes SET created_at = created_at - interval '5 minutes'")
            .execute(&api.pool)
            .await
            .unwrap();
        let (status, _, _) = api
            .call(
                "POST",
                "/auth/codes",
                None,
                None,
                Some(json!({ "contact": "maria@example.com" })),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(api.sent_with("login_code").await.len(), sent_before + 1);

        let (status, _, free) = api
            .call(
                "POST",
                "/users",
                None,
                None,
                Some(sign_up(
                    "Pedro",
                    "pedro@example.com",
                    "(14) 98888-7777",
                    "529.982.247-25",
                )),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{free}");

        let pending = ask_contact_change(&api, &token, json!({ "phone": "(14) 98888-7777" })).await;
        assert_eq!(pending["data"]["channel"], "whatsapp");
        let sent = api.sent_with("contact_change_code").await;
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].destination, "+5514988887777");
        let (status, answer) = confirm_contact_change(
            &api,
            &token,
            json!({ "phone": "(14) 98888-7777", "code": code_in(&sent[0]) }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        api.dispatcher.deliver_pending().await;
        let (_, _, me) = api.call("GET", "/me", Some(&token), None, None).await;
        assert_eq!(me["data"]["phone_proven"], true);
        let (status, _, taken) = api
            .call(
                "POST",
                "/users",
                None,
                None,
                Some(sign_up(
                    "José",
                    "jose@example.com",
                    "(14) 98888-7777",
                    "111.444.777-35",
                )),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT, "{taken}");
        assert_eq!(taken["error"]["code"], "phone_in_use");

        sqlx::query("UPDATE auth.login_codes SET created_at = created_at - interval '5 minutes'")
            .execute(&api.pool)
            .await
            .unwrap();
        let (status, _, _) = api
            .call(
                "POST",
                "/auth/codes",
                None,
                None,
                Some(json!({ "contact": "(14) 98888-7777" })),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let sent = api.sent_with("login_code").await;
        let last = sent.last().unwrap();
        assert_eq!(last.destination, "+5514988887777");
        let (status, _, body) = api
            .call(
                "POST",
                "/auth/sessions",
                None,
                None,
                Some(json!({ "contact": "(14) 98888-7777", "code": code_in(last) })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    #[sqlx::test]
    async fn every_code_is_sent_by_the_dispatcher_of_the_codes(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let [codes, _] = crate::dispatcher::Dispatcher::codes_and_others(
            &api.pool,
            crate::subscribers(
                &api.pool,
                &config(Environment::Production),
                api.messages.clone(),
                &gateways(),
            ),
        );
        let api = Running {
            dispatcher: codes,
            ..api
        };

        confirmed_user_ana(&api).await;
        ask_contact_change(&api, &token, json!({ "email": "outra@example.com" })).await;
        let (status, _, body) = api
            .call(
                "POST",
                "/company/purge",
                Some(&token),
                Some(&company),
                Some(json!({ "channel": "whatsapp" })),
            )
            .await;

        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        for (template, sent) in [
            ("sign_up_code", 2),
            ("contact_change_code", 1),
            ("company_purge_code", 1),
        ] {
            assert_eq!(api.sent_with(template).await.len(), sent, "{template}");
        }
    }

    #[sqlx::test]
    async fn ac8_only_the_code_of_the_last_request_works(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        ask_contact_change(&api, &token, json!({ "email": "primeira@example.com" })).await;
        ask_contact_change(&api, &token, json!({ "email": "segunda@example.com" })).await;
        let sent = api.sent_with("contact_change_code").await;
        assert_eq!(sent.len(), 2);
        let first = sent
            .iter()
            .find(|message| message.destination == "primeira@example.com")
            .unwrap();
        let second = sent
            .iter()
            .find(|message| message.destination == "segunda@example.com")
            .unwrap();

        let (stale, error) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "primeira@example.com", "code": code_in(first) }),
        )
        .await;
        let (status, _) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "segunda@example.com", "code": code_in(second) }),
        )
        .await;

        assert_eq!(stale, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error["error"]["code"], "invalid_code");
        assert_eq!(status, StatusCode::OK);
        assert_eq!(email_of_me(&api, &token).await, "segunda@example.com");
    }

    #[sqlx::test]
    async fn ac8_the_last_request_wins_even_when_its_event_is_handled_first(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        ask_contact_change(&api, &token, json!({ "email": "primeira@example.com" })).await;
        ask_contact_change(&api, &token, json!({ "email": "segunda@example.com" })).await;
        sqlx::query(
            "UPDATE outbox.events SET created_at = created_at - interval '1 hour'
             WHERE event_type = 'ContactChangeRequested'
               AND payload->'payload'->>'destination' = 'segunda@example.com'",
        )
        .execute(&api.pool)
        .await
        .unwrap();

        let sent = api.sent_with("contact_change_code").await;

        let order: Vec<&str> = sent
            .iter()
            .map(|message| message.destination.as_str())
            .collect();
        assert_eq!(order, ["segunda@example.com", "primeira@example.com"]);
        let (stale, error) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "primeira@example.com", "code": code_in(&sent[1]) }),
        )
        .await;
        let (status, body) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "segunda@example.com", "code": code_in(&sent[0]) }),
        )
        .await;
        assert_eq!(stale, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error["error"]["code"], "invalid_code");
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(email_of_me(&api, &token).await, "segunda@example.com");
    }

    #[sqlx::test]
    async fn ac9_a_contact_taken_before_the_confirmation_is_dropped(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        ask_contact_change(&api, &token, json!({ "email": "ana@example.com" })).await;
        let code = code_in(&api.sent_with("contact_change_code").await[0]);
        confirmed_user_ana(&api).await;

        let (status, _) = confirm_contact_change(
            &api,
            &token,
            json!({ "email": "ana@example.com", "code": code }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(email_of_me(&api, &token).await, "dora@example.com");
        let (pending, dropped): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM party.contact_changes),
                    (SELECT count(*) FROM outbox.events
                     WHERE event_type = 'ActionPerformed'
                       AND payload->'payload'->>'action' = 'party.contact_change.remove')
                    + (SELECT count(*) FROM audit.change_records
                       WHERE action = 'party.contact_change.remove')",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!((pending, dropped), (0, 1));
    }

    #[sqlx::test]
    async fn ac12_a_second_request_within_a_minute_sends_no_second_code(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        ask_contact_change(&api, &token, json!({ "email": "nova@example.com" })).await;
        ask_contact_change(&api, &token, json!({ "email": "nova@example.com" })).await;

        assert_eq!(api.sent_with("contact_change_code").await.len(), 1);
    }

    #[sqlx::test]
    async fn ac12_a_sixth_code_within_an_hour_for_the_same_contact_is_not_sent(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        for sent in 1..=5 {
            ask_contact_change(&api, &token, json!({ "email": "nova@example.com" })).await;
            assert_eq!(api.sent_with("contact_change_code").await.len(), sent);
            sqlx::query(
                "UPDATE auth.login_codes SET created_at = created_at - interval '2 minutes'",
            )
            .execute(&api.pool)
            .await
            .unwrap();
        }
        let answer = ask_contact_change(&api, &token, json!({ "email": "nova@example.com" })).await;

        assert_eq!(answer["data"]["destination"], "nova@example.com");
        assert_eq!(api.sent_with("contact_change_code").await.len(), 5);
        let pending: i64 = sqlx::query_scalar("SELECT count(*) FROM party.contact_changes")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(pending, 1);
    }

    #[sqlx::test]
    async fn the_contact_change_routes_need_an_allowed_origin_with_the_cookie(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let attempt = |uri: &'static str, origin: Option<&'static str>, body: Value| {
            let mut builder = Request::builder()
                .method("POST")
                .uri(uri)
                .header("content-type", "application/json")
                .header("cookie", format!("session={token}"));
            if let Some(origin) = origin {
                builder = builder.header("origin", origin);
            }
            builder.body(Body::from(body.to_string())).unwrap()
        };

        for (uri, body) in [
            (
                "/me/contact-changes",
                json!({ "email": "nova@example.com" }),
            ),
            (
                "/auth/contact-changes",
                json!({ "email": "nova@example.com", "code": "123456" }),
            ),
        ] {
            for origin in [None, Some("https://evil.example.com")] {
                let response = api
                    .router
                    .clone()
                    .oneshot(attempt(uri, origin, body.clone()))
                    .await
                    .unwrap();

                assert_eq!(response.status(), StatusCode::FORBIDDEN, "{uri}");
            }
        }

        let pending: i64 = sqlx::query_scalar("SELECT count(*) FROM party.contact_changes")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(pending, 0);
        let allowed = api
            .router
            .clone()
            .oneshot(attempt(
                "/me/contact-changes",
                Some("https://app.example.com"),
                json!({ "email": "nova@example.com" }),
            ))
            .await
            .unwrap();
        assert_eq!(allowed.status(), StatusCode::ACCEPTED);
    }

    #[sqlx::test]
    async fn asking_to_purge_a_company_shares_the_rate_limit_budget_but_canceling_does_not(
        pool: PgPool,
    ) {
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();
        let removed_company = format!("/companies/{}/purge", Uuid::now_v7());
        let request = |path: &str| {
            Request::post(path)
                .header("x-forwarded-for", "203.0.113.9")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "channel": "email" }).to_string()))
                .unwrap()
        };
        for index in 0..20 {
            let path = match index % 3 {
                0 => "/company/purge",
                1 => removed_company.as_str(),
                _ => "/auth/login",
            };
            let response = router.clone().oneshot(request(path)).await.unwrap();
            assert_ne!(response.status(), StatusCode::TOO_MANY_REQUESTS, "{path}");
        }

        for path in ["/company/purge", removed_company.as_str()] {
            let response = router.clone().oneshot(request(path)).await.unwrap();
            assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS, "{path}");
            assert_eq!(
                body_of(response).await["error"]["code"],
                "too_many_requests"
            );
        }
        let cancel = format!("{removed_company}/cancel");
        for path in ["/company/purge/cancel", cancel.as_str()] {
            let response = router.clone().oneshot(request(path)).await.unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
        }
    }

    #[sqlx::test]
    async fn the_company_purge_requests_need_an_allowed_origin_with_the_cookie(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let attempt = |origin: Option<&'static str>| {
            let mut builder = Request::builder()
                .method("POST")
                .uri("/company/purge")
                .header("content-type", "application/json")
                .header("cookie", format!("session={token}"))
                .header("x-company-id", company.as_str());
            if let Some(origin) = origin {
                builder = builder.header("origin", origin);
            }
            builder
                .body(Body::from(json!({ "channel": "email" }).to_string()))
                .unwrap()
        };

        for origin in [None, Some("https://evil.example.com")] {
            let response = api.router.clone().oneshot(attempt(origin)).await.unwrap();

            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{origin:?}");
        }

        let requests: i64 = sqlx::query_scalar("SELECT count(*) FROM party.company_purge_requests")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(requests, 0);
        let allowed = api
            .router
            .clone()
            .oneshot(attempt(Some("https://app.example.com")))
            .await
            .unwrap();
        assert_eq!(allowed.status(), StatusCode::ACCEPTED);
    }

    #[sqlx::test]
    async fn the_scale_exists_only_for_grain_merchants_and_finance_tasks_and_staff_for_both_kinds(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let grain_merchant = api.company_of(&token).await;
        let (status, _, body) = api
            .call(
                "POST",
                "/companies",
                Some(&token),
                None,
                Some(json!({
                    "name": "Fazenda Santa Rita",
                    "document": "11.444.777/0001-61",
                    "kind": "farm"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let farm = body["data"]["id"].as_str().unwrap().to_string();

        let (scales_of_merchant, _, _) = api
            .call("GET", "/scales", Some(&token), Some(&grain_merchant), None)
            .await;
        let (scales_of_farm, _, scales_body) = api
            .call("GET", "/scales", Some(&token), Some(&farm), None)
            .await;
        let (accounts_of_farm, _, _) = api
            .call("GET", "/accounts", Some(&token), Some(&farm), None)
            .await;
        let (areas_of_merchant, _, _) = api
            .call("GET", "/areas", Some(&token), Some(&grain_merchant), None)
            .await;
        let (areas_of_farm, _, _) = api
            .call("GET", "/areas", Some(&token), Some(&farm), None)
            .await;
        let (employees_of_farm, _, _) = api
            .call("GET", "/employees", Some(&token), Some(&farm), None)
            .await;
        let (employees_of_anonymous, _, _) =
            api.call("GET", "/employees", None, Some(&farm), None).await;
        let (areas_of_anonymous, _, _) = api.call("GET", "/areas", None, Some(&farm), None).await;

        assert_eq!(scales_of_merchant, StatusCode::OK);
        assert_eq!(scales_of_farm, StatusCode::NOT_FOUND);
        assert_eq!(scales_body["error"]["code"], "not_found");
        assert_eq!(accounts_of_farm, StatusCode::OK);
        assert_eq!(areas_of_merchant, StatusCode::OK);
        assert_eq!(areas_of_farm, StatusCode::OK);
        assert_eq!(areas_of_anonymous, StatusCode::UNAUTHORIZED);
        assert_eq!(employees_of_farm, StatusCode::OK);
        assert_eq!(employees_of_anonymous, StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test]
    async fn drying_exists_only_for_grain_merchants_and_procurement_for_both_kinds(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let grain_merchant = api.company_of(&token).await;
        let (status, _, body) = api
            .call(
                "POST",
                "/companies",
                Some(&token),
                None,
                Some(json!({
                    "name": "Fazenda Santa Rita",
                    "document": "11.444.777/0001-61",
                    "kind": "farm"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let farm = body["data"]["id"].as_str().unwrap().to_string();

        let (dryers_of_merchant, _, _) = api
            .call("GET", "/dryers", Some(&token), Some(&grain_merchant), None)
            .await;
        let (dryers_of_farm, _, dryers_body) = api
            .call("GET", "/dryers", Some(&token), Some(&farm), None)
            .await;
        let (dryers_of_anonymous, _, _) = api.call("GET", "/dryers", None, None, None).await;
        let (requests_of_merchant, _, _) = api
            .call(
                "GET",
                "/purchase-requests",
                Some(&token),
                Some(&grain_merchant),
                None,
            )
            .await;
        let (requests_of_farm, _, _) = api
            .call("GET", "/purchase-requests", Some(&token), Some(&farm), None)
            .await;
        let (requests_of_anonymous, _, _) = api
            .call("GET", "/purchase-requests", None, None, None)
            .await;

        assert_eq!(dryers_of_merchant, StatusCode::OK);
        assert_eq!(dryers_of_farm, StatusCode::NOT_FOUND);
        assert_eq!(dryers_body["error"]["code"], "not_found");
        assert_eq!(dryers_of_anonymous, StatusCode::UNAUTHORIZED);
        assert_eq!(requests_of_merchant, StatusCode::OK);
        assert_eq!(requests_of_farm, StatusCode::OK);
        assert_eq!(requests_of_anonymous, StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test]
    async fn service_contracts_and_statements_exist_only_for_grain_merchants(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let grain_merchant = api.company_of(&token).await;
        let (status, _, body) = api
            .call(
                "POST",
                "/companies",
                Some(&token),
                None,
                Some(json!({
                    "name": "Fazenda Santa Rita",
                    "document": "11.444.777/0001-61",
                    "kind": "farm"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let farm = body["data"]["id"].as_str().unwrap().to_string();

        for path in [
            "/service-contracts",
            "/service-contracts/next-number",
            "/service-statements",
        ] {
            let (of_merchant, _, merchant_body) = api
                .call("GET", path, Some(&token), Some(&grain_merchant), None)
                .await;
            let (of_farm, _, farm_body) =
                api.call("GET", path, Some(&token), Some(&farm), None).await;
            let (of_anonymous, _, _) = api.call("GET", path, None, None, None).await;

            assert_eq!(of_merchant, StatusCode::OK, "{path}: {merchant_body}");
            assert_eq!(of_farm, StatusCode::NOT_FOUND, "{path}");
            assert_eq!(farm_body["error"]["code"], "not_found", "{path}");
            assert_eq!(of_anonymous, StatusCode::UNAUTHORIZED, "{path}");
        }

        let (write_of_farm, _, _) = api
            .call(
                "POST",
                "/service-statements/preview",
                Some(&token),
                Some(&farm),
                Some(json!({})),
            )
            .await;
        assert_eq!(write_of_farm, StatusCode::NOT_FOUND);
    }

    #[sqlx::test]
    async fn the_shareholder_position_exists_only_for_grain_merchants(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let grain_merchant = api.company_of(&token).await;
        let (status, _, body) = api
            .call(
                "POST",
                "/companies",
                Some(&token),
                None,
                Some(json!({
                    "name": "Fazenda Santa Rita",
                    "document": "11.444.777/0001-61",
                    "kind": "farm"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let farm = body["data"]["id"].as_str().unwrap().to_string();

        let (of_merchant, _, merchant_body) = api
            .call(
                "GET",
                "/shareholder-positions",
                Some(&token),
                Some(&grain_merchant),
                None,
            )
            .await;
        let (of_farm, _, farm_body) = api
            .call(
                "GET",
                "/shareholder-positions",
                Some(&token),
                Some(&farm),
                None,
            )
            .await;
        let (of_anonymous, _, _) = api
            .call("GET", "/shareholder-positions", None, None, None)
            .await;
        let (write_of_farm, _, _) = api
            .call(
                "POST",
                "/shareholder-reference-prices",
                Some(&token),
                Some(&farm),
                Some(json!({})),
            )
            .await;
        for (method, of_the_merchant) in [("GET", StatusCode::OK), ("PUT", StatusCode::BAD_REQUEST)]
        {
            for (company, expected) in [
                (&grain_merchant, of_the_merchant),
                (&farm, StatusCode::NOT_FOUND),
            ] {
                let (status, _, body) = api
                    .call(
                        method,
                        "/shareholder-farms",
                        Some(&token),
                        Some(company),
                        (method == "PUT").then(|| json!({})),
                    )
                    .await;
                assert_eq!(status, expected, "{method} {body}");
            }
        }

        assert_eq!(of_merchant, StatusCode::OK, "{merchant_body}");
        assert_eq!(merchant_body["data"], json!([]));
        assert_eq!(of_farm, StatusCode::NOT_FOUND);
        assert_eq!(farm_body["error"]["code"], "not_found");
        assert_eq!(of_anonymous, StatusCode::UNAUTHORIZED);
        assert_eq!(write_of_farm, StatusCode::NOT_FOUND);
    }

    #[sqlx::test]
    async fn the_withheld_taxes_exist_only_for_grain_merchants(pool: PgPool) {
        let api = Running::start(pool.clone()).await;
        let token = api.sign_up_and_log_in().await;
        let grain_merchant = api.company_of(&token).await;
        let (status, _, body) = api
            .call(
                "POST",
                "/companies",
                Some(&token),
                None,
                Some(json!({
                    "name": "Fazenda Santa Rita",
                    "document": "11.444.777/0001-61",
                    "kind": "farm"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let farm = body["data"]["id"].as_str().unwrap().to_string();
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.withholding_taxes
             (id, company_id, name, rate, withheld_by_default, active, payee_id, due_day, created_at)
             VALUES ($1, $2, 'Funrural', 163, true, true, $3, 20, now())",
        )
        .bind(id)
        .bind(farm.parse::<Uuid>().unwrap())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();

        let (of_merchant, _, merchant_body) = api
            .call(
                "GET",
                "/withholding-taxes",
                Some(&token),
                Some(&grain_merchant),
                None,
            )
            .await;
        let (of_anonymous, _, _) = api
            .call("GET", "/withholding-taxes", None, None, None)
            .await;
        assert_eq!(of_merchant, StatusCode::OK, "{merchant_body}");
        assert_eq!(of_anonymous, StatusCode::UNAUTHORIZED);

        for (method, path) in [
            ("GET", "/withholding-taxes".to_string()),
            ("POST", "/withholding-taxes".to_string()),
            ("GET", format!("/withholding-taxes/{id}")),
            ("PATCH", format!("/withholding-taxes/{id}")),
            ("DELETE", format!("/withholding-taxes/{id}")),
            ("GET", format!("/producer-withholdings/{id}")),
            ("PATCH", format!("/producer-withholdings/{id}")),
            (
                "GET",
                "/purchase-withholdings?from=2026-03-01&to=2026-03-31".to_string(),
            ),
            (
                "GET",
                "/purchase-withholdings/guides?from=2026-03-01&to=2026-03-31".to_string(),
            ),
            ("GET", "/purchase-withholdings/waiting-for-note".to_string()),
            (
                "GET",
                format!("/purchase-withholdings/waiting-for-note/purchases?title_id={id}"),
            ),
            ("GET", "/withholding-notices".to_string()),
            (
                "POST",
                "/purchase-withholdings/recompute-competence".to_string(),
            ),
        ] {
            let sent = matches!(method, "POST" | "PATCH").then(|| json!({}));
            let (status, _, body) = api
                .call(method, &path, Some(&token), Some(&farm), sent)
                .await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}: {body}");
            assert_eq!(body["error"]["code"], "not_found", "{method} {path}");
        }

        let kept: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.withholding_taxes WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(kept, 1);
    }

    #[sqlx::test]
    async fn payroll_is_mounted_inside_the_auth_and_module_gates(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;

        let (owner, _, body) = api
            .call(
                "GET",
                "/payroll/cost-centers",
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        let (anonymous, _, _) = api
            .call("GET", "/payroll/cost-centers", None, None, None)
            .await;
        let (no_company, _, _) = api
            .call("GET", "/payroll/cost-centers", Some(&token), None, None)
            .await;

        assert_eq!(owner, StatusCode::OK, "{body}");
        assert!(
            body["data"]
                .as_array()
                .unwrap()
                .iter()
                .any(|center| center["kind"] == "administrative"),
            "{body}"
        );
        assert_eq!(anonymous, StatusCode::UNAUTHORIZED);
        assert_ne!(no_company, StatusCode::OK);
    }

    #[sqlx::test]
    async fn farming_exists_only_for_farms(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let grain_merchant = api.company_of(&token).await;
        let (status, _, body) = api
            .call(
                "POST",
                "/companies",
                Some(&token),
                None,
                Some(json!({
                    "name": "Fazenda Santa Rita",
                    "document": "11.444.777/0001-61",
                    "kind": "farm"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let farm = body["data"]["id"].as_str().unwrap().to_string();

        let (properties_of_merchant, _, merchant_body) = api
            .call(
                "GET",
                "/properties",
                Some(&token),
                Some(&grain_merchant),
                None,
            )
            .await;
        let (properties_of_farm, _, _) = api
            .call("GET", "/properties", Some(&token), Some(&farm), None)
            .await;
        let (properties_of_anonymous, _, _) =
            api.call("GET", "/properties", None, None, None).await;

        assert_eq!(properties_of_merchant, StatusCode::NOT_FOUND);
        assert_eq!(merchant_body["error"]["code"], "not_found");
        assert_eq!(properties_of_farm, StatusCode::OK);
        assert_eq!(properties_of_anonymous, StatusCode::UNAUTHORIZED);

        let planting = Uuid::now_v7();
        for uri in [
            "/field-applications".to_string(),
            format!("/field-applications/{planting}"),
            format!("/plantings/{planting}/costs"),
        ] {
            let (of_merchant, _, _) = api
                .call("GET", &uri, Some(&token), Some(&grain_merchant), None)
                .await;
            assert_eq!(of_merchant, StatusCode::NOT_FOUND, "{uri}");
        }
        let (applications_of_farm, _, _) = api
            .call(
                "GET",
                "/field-applications",
                Some(&token),
                Some(&farm),
                None,
            )
            .await;
        assert_eq!(applications_of_farm, StatusCode::OK);
        let (cancel_of_merchant, _, _) = api
            .call(
                "POST",
                &format!("/field-applications/{planting}/cancel"),
                Some(&token),
                Some(&grain_merchant),
                None,
            )
            .await;
        assert_eq!(cancel_of_merchant, StatusCode::NOT_FOUND);
    }

    #[sqlx::test]
    async fn a_grain_merchant_reaches_no_farming_route_and_writes_nothing(pool: PgPool) {
        let api = Running::start(pool.clone()).await;
        let token = api.sign_up_and_log_in().await;
        let grain_merchant = api.company_of(&token).await;
        let id = Uuid::now_v7();
        let mut statuses = Vec::new();
        for resource in ["properties", "fields", "plantings"] {
            for (method, path) in [
                ("GET", format!("/{resource}")),
                ("POST", format!("/{resource}")),
                ("GET", format!("/{resource}/{id}")),
                ("PATCH", format!("/{resource}/{id}")),
                ("DELETE", format!("/{resource}/{id}")),
                ("POST", format!("/{resource}/{id}/purge")),
            ] {
                let (status, _, body) = api
                    .call(
                        method,
                        &path,
                        Some(&token),
                        Some(&grain_merchant),
                        Some(json!({ "name": "Fazenda Santa Rita" })),
                    )
                    .await;
                statuses.push((method, path, status, body["error"]["code"].clone()));
            }
        }

        assert!(
            statuses
                .iter()
                .all(|(_, _, status, code)| *status == StatusCode::NOT_FOUND && code == "not_found"),
            "{statuses:?}"
        );
        let properties: i64 = sqlx::query_scalar("SELECT count(*) FROM farming.properties")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(properties, 0);
    }

    #[sqlx::test]
    async fn a_40_mb_video_passes_the_app_to_its_observation(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let mut ids = Vec::new();
        for (path, body) in [
            ("/areas", json!({ "name": "Barracão" })),
            (
                "/sectors",
                json!({ "name": "Oficina", "caretaker_ids": [], "frequency_days": 7 }),
            ),
            (
                "/observations",
                json!({ "text": "Visto na ronda", "situation": "ok" }),
            ),
        ] {
            let mut body = body;
            match path {
                "/sectors" => body["area_id"] = json!(ids[0]),
                "/observations" => body["sector_id"] = json!(ids[1]),
                _ => {}
            }
            let (status, _, answer) = api
                .call("POST", path, Some(&token), Some(&company), Some(body))
                .await;
            assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
            ids.push(answer["data"]["id"].as_str().unwrap().to_string());
        }
        let mut video = b"\0\0\0\x18ftypisom\0\0\0\0isomavc1".to_vec();
        video.resize(40 * 1024 * 1024, 7);
        let mut form = b"--b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"ronda.mp4\"\r\nContent-Type: video/mp4\r\n\r\n".to_vec();
        form.extend_from_slice(&video);
        form.extend_from_slice(b"\r\n--b--\r\n");
        let request = Request::builder()
            .method("POST")
            .uri(format!("/observations/{}/attachments", ids[2]))
            .header("origin", "https://app.example.com")
            .header("content-type", "multipart/form-data; boundary=b")
            .header("content-length", form.len())
            .header("cookie", format!("session={token}"))
            .header("x-company-id", &company)
            .body(Body::from(form))
            .unwrap();

        let response = api.router.clone().oneshot(request).await.unwrap();

        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert_eq!(body["data"]["kind"], "video");
        assert_eq!(body["data"]["size_bytes"], video.len());
    }

    #[sqlx::test]
    async fn the_exports_of_purged_companies_need_only_the_user(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        let (anonymous, _, _) = api.call("GET", "/company-exports", None, None, None).await;
        let (user, _, body) = api
            .call(
                "GET",
                "/company-exports",
                Some(&token),
                Some("not-a-company"),
                None,
            )
            .await;

        assert_eq!(anonymous, StatusCode::UNAUTHORIZED);
        assert_eq!(user, StatusCode::OK, "{body}");
        assert_eq!(body["data"], json!([]));
    }

    #[sqlx::test]
    async fn without_the_fiscal_gateway_the_fiscal_routes_are_not_served(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;

        let (status, _, body) = api
            .call("GET", "/invoices", Some(&token), Some(&company), None)
            .await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"]["code"], "route_not_found");
    }

    #[sqlx::test]
    async fn every_subscriber_fails_an_undecodable_payload_without_showing_its_values(
        pool: PgPool,
    ) {
        let config = config(Environment::Production);
        let subscribers = crate::subscribers(
            &pool,
            &config,
            Arc::new(SentMessages::default()),
            &gateways(),
        );
        let marker = "LEAK-5f3c9a1e-7b2d";
        let keys = [
            "id",
            "user_id",
            "company_id",
            "partner_id",
            "member_id",
            "requested_by",
            "purge_request_id",
            "owner_ids",
            "channel",
            "purpose",
            "destination",
            "email",
            "phone",
            "name",
            "code",
            "expires_at",
            "occurred_at",
            "purge_at",
            "confirmation_channel",
        ];
        let object: serde_json::Map<String, Value> = keys
            .iter()
            .map(|key| (key.to_string(), json!(marker)))
            .collect();

        assert!(subscribers.len() >= 20);
        for subscriber in subscribers {
            for payload in [json!(marker), Value::Object(object.clone())] {
                let mut envelope = shared_kernel::events::EventEnvelope::new(
                    &Caller::system(None),
                    &shared_kernel::events::UserConfirmed {
                        user_id: Uuid::now_v7(),
                        channel: None,
                    },
                );
                envelope.event_type = subscriber.event_type().to_string();
                envelope.payload = payload;

                let error = subscriber
                    .handle(&envelope)
                    .await
                    .expect_err(subscriber.name())
                    .to_string();

                assert!(!error.contains(marker), "{}: {error}", subscriber.name());
            }
        }
    }

    #[sqlx::test]
    async fn removing_a_user_ends_their_sessions(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;

        let (status, _, _) = api.call("DELETE", "/me", Some(&token), None, None).await;
        assert_eq!(status, StatusCode::OK);

        let _: Uuid = api
            .after_delivery("SELECT id FROM auth.sessions WHERE ended_at IS NOT NULL")
            .await;
        let (status, _, _) = api.call("GET", "/me", Some(&token), None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    async fn session_of(pool: &PgPool, user_id: Uuid) -> String {
        let token = Uuid::now_v7().to_string();
        sqlx::query(
            "INSERT INTO auth.sessions (id, user_id, token_hash, created_at, expires_at)
             VALUES ($1, $2, encode(sha256(convert_to($3, 'UTF8')), 'hex'), now(),
                     now() + interval '1 day')",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(&token)
        .execute(pool)
        .await
        .unwrap();
        token
    }

    async fn company_of_record(api: &Running, headers: &axum::http::HeaderMap) -> Option<Uuid> {
        api.dispatcher.deliver_pending().await;
        let request_id: Uuid = headers["x-request-id"].to_str().unwrap().parse().unwrap();
        sqlx::query_scalar("SELECT company_id FROM audit.request_records WHERE request_id = $1")
            .bind(request_id)
            .fetch_one(&api.pool)
            .await
            .unwrap()
    }

    fn routes_without_a_company(spec: &Value) -> Vec<(String, String)> {
        let mut routes = Vec::new();
        for (path, item) in spec["paths"].as_object().unwrap() {
            for (method, operation) in item.as_object().unwrap() {
                if !["get", "post", "put", "patch", "delete"].contains(&method.as_str()) {
                    continue;
                }
                let takes_company = operation["parameters"]
                    .as_array()
                    .is_some_and(|parameters| {
                        parameters.iter().any(|parameter| {
                            parameter["$ref"] == "#/components/parameters/XCompanyId"
                        })
                    });
                if !takes_company && path != "/health" {
                    routes.push((method.to_uppercase(), path.clone()));
                }
            }
        }
        routes.sort_by_key(|(method, path)| (method == "DELETE" && path == "/me", path.clone()));
        routes
    }

    #[sqlx::test]
    async fn every_route_that_takes_only_the_caller_is_recorded_without_the_company(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let user_id: Uuid = api.after_delivery("SELECT id FROM party.users").await;
        let foreign = Uuid::now_v7().to_string();
        let routes = routes_without_a_company(&serde_json::to_value(openapi::spec()).unwrap());
        for expected in [
            ("GET", "/me"),
            ("GET", "/permissions"),
            ("GET", "/auth/sessions"),
            ("GET", "/companies"),
            ("POST", "/companies/{id}/purge"),
            ("GET", "/company-exports/{id}/download"),
        ] {
            assert!(
                routes.contains(&(expected.0.to_string(), expected.1.to_string())),
                "{expected:?} is not a route without a company"
            );
        }

        for (method, template) in &routes {
            for header_company in [company.as_str(), foreign.as_str()] {
                let path = template.replace("{id}", &Uuid::now_v7().to_string());
                let session = session_of(&api.pool, user_id).await;

                let (status, headers, _) = api
                    .call(
                        method,
                        &path,
                        Some(&session),
                        Some(header_company),
                        Some(json!({})),
                    )
                    .await;

                assert_ne!(
                    status,
                    StatusCode::FORBIDDEN,
                    "{method} {template} with {header_company} was refused for the company header"
                );
                assert_eq!(
                    company_of_record(&api, &headers).await,
                    None,
                    "{method} {template} with {header_company} was recorded with a company"
                );
            }
        }
    }

    #[sqlx::test]
    async fn the_purge_of_a_company_is_recorded_without_the_company_even_for_its_own_id(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let (removed, removal_headers, _) = api
            .call("DELETE", "/company", Some(&token), Some(&company), None)
            .await;
        assert_eq!(removed, StatusCode::OK);

        let (status, headers, body) = api
            .call(
                "POST",
                &format!("/companies/{company}/purge"),
                Some(&token),
                Some(&company),
                Some(json!({ "channel": "email" })),
            )
            .await;

        assert!(status.is_success(), "{status} {body}");
        assert_eq!(
            company_of_record(&api, &removal_headers).await,
            Some(company.parse().unwrap())
        );
        assert_eq!(company_of_record(&api, &headers).await, None);
    }

    #[sqlx::test]
    async fn an_integration_key_on_a_route_without_a_company_is_recorded_with_its_own_company(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let company_id: Uuid = company.parse().unwrap();
        let (_, _, created) = api
            .call(
                "POST",
                "/integration-keys",
                Some(&token),
                Some(&company),
                Some(json!({ "name": "Automação", "permissions": ["partner:read"] })),
            )
            .await;
        let key = format!("Bearer {}", created["key"].as_str().unwrap());

        let (status, headers, _) = api
            .call("GET", "/permissions", Some(&key), None, None)
            .await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(company_of_record(&api, &headers).await, Some(company_id));
    }

    #[sqlx::test]
    async fn the_routes_that_take_the_actor_are_recorded_with_the_company_even_when_refused(
        pool: PgPool,
    ) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let company_id: Uuid = company.parse().unwrap();
        let (_, _, created) = api
            .call(
                "POST",
                "/integration-keys",
                Some(&token),
                Some(&company),
                Some(json!({ "name": "Automação", "permissions": ["partner:read"] })),
            )
            .await;
        let key = format!("Bearer {}", created["key"].as_str().unwrap());
        let missing = Uuid::now_v7();

        let reads = api
            .call("GET", "/partners", Some(&token), Some(&company), None)
            .await;
        let not_found = api
            .call(
                "GET",
                &format!("/partners/{missing}"),
                Some(&token),
                Some(&company),
                None,
            )
            .await;
        let malformed = api
            .call("POST", "/partners", Some(&token), Some(&company), None)
            .await;
        let refused = api.call("GET", "/members", Some(&key), None, None).await;
        let allowed = api.call("GET", "/partners", Some(&key), None, None).await;

        assert_eq!(reads.0, StatusCode::OK);
        assert_eq!(not_found.0, StatusCode::NOT_FOUND);
        assert_eq!(malformed.0, StatusCode::BAD_REQUEST);
        assert_eq!(refused.0, StatusCode::FORBIDDEN);
        assert_eq!(allowed.0, StatusCode::OK);
        for (name, reply) in [
            ("a list", &reads),
            ("a missing record", &not_found),
            ("a malformed body", &malformed),
            ("a refused key", &refused),
            ("an allowed key", &allowed),
        ] {
            assert_eq!(
                company_of_record(&api, &reply.1).await,
                Some(company_id),
                "{name}"
            );
        }
    }

    #[sqlx::test]
    async fn a_request_stopped_before_its_handler_is_recorded_without_the_company(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;

        let (anonymous, anonymous_headers, _) = api
            .call("GET", "/partners", None, Some(&company), None)
            .await;
        let (unknown_route, unknown_headers, _) = api
            .call("GET", "/nothing-here", Some(&token), Some(&company), None)
            .await;

        assert_eq!(anonymous, StatusCode::UNAUTHORIZED);
        assert_eq!(unknown_route, StatusCode::NOT_FOUND);
        assert_eq!(company_of_record(&api, &anonymous_headers).await, None);
        assert_eq!(company_of_record(&api, &unknown_headers).await, None);
    }

    fn assert_hardened(path: &str, label: &str, headers: &axum::http::HeaderMap) {
        for (name, expected) in [
            ("x-content-type-options", "nosniff"),
            ("cache-control", "no-store"),
            (
                "strict-transport-security",
                "max-age=63072000; includeSubDomains",
            ),
            (
                "content-security-policy",
                "default-src 'none'; frame-ancestors 'none'",
            ),
            ("cross-origin-resource-policy", "same-site"),
        ] {
            let values: Vec<_> = headers.get_all(name).iter().collect();
            assert_eq!(values.len(), 1, "{label} {path}: {name} {values:?}");
            assert_eq!(values[0], expected, "{label} {path}: {name}");
        }
    }

    #[sqlx::test]
    async fn every_kind_of_answer_carries_the_security_headers_once(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let (_, _, created) = api
            .call(
                "POST",
                "/integration-keys",
                Some(&token),
                Some(&company),
                Some(json!({ "name": "Automação", "permissions": ["partner:read"] })),
            )
            .await;
        let key = format!("Bearer {}", created["key"].as_str().unwrap());
        let oversized = format!(r#"{{"name":"{}"}}"#, "a".repeat(3 * 1024 * 1024));
        let send = |request: Request<Body>| {
            let router = api.router.clone();
            async move { router.oneshot(request).await.unwrap() }
        };
        let json_request = |method: &str, path: &str, body: String| {
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .header("origin", "https://app.example.com")
                .body(Body::from(body))
                .unwrap()
        };

        let answers = [
            (
                "200",
                send(Request::get("/health").body(Body::empty()).unwrap()).await,
            ),
            (
                "200 api",
                send(
                    Request::get("/me")
                        .header("cookie", format!("session={token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await,
            ),
            (
                "201",
                send(
                    Request::post("/partners")
                        .header("cookie", format!("session={token}"))
                        .header("x-company-id", company.as_str())
                        .header("origin", "https://app.example.com")
                        .header("content-type", "application/json")
                        .body(Body::from(
                            json!({
                                "name": "João da Silva",
                                "phone": "(14) 98888-7777",
                                "document": "529.982.247-25",
                                "types": ["producer"]
                            })
                            .to_string(),
                        ))
                        .unwrap(),
                )
                .await,
            ),
            (
                "401",
                send(Request::get("/me").body(Body::empty()).unwrap()).await,
            ),
            (
                "401 cleared cookie",
                send(
                    Request::get("/me")
                        .header("cookie", "session=stale")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await,
            ),
            (
                "403 csrf",
                send(
                    Request::post("/auth/sessions")
                        .header("cookie", format!("session={token}"))
                        .header("content-type", "application/json")
                        .body(Body::from("{}"))
                        .unwrap(),
                )
                .await,
            ),
            (
                "403 permission",
                send(
                    Request::get("/members")
                        .header("authorization", key.as_str())
                        .body(Body::empty())
                        .unwrap(),
                )
                .await,
            ),
            (
                "404 route",
                send(Request::get("/nothing/here").body(Body::empty()).unwrap()).await,
            ),
            (
                "404 record",
                send(
                    Request::get(format!("/partners/{}", Uuid::now_v7()))
                        .header("cookie", format!("session={token}"))
                        .header("x-company-id", company.as_str())
                        .body(Body::empty())
                        .unwrap(),
                )
                .await,
            ),
            (
                "405 api",
                send(Request::put("/permissions").body(Body::empty()).unwrap()).await,
            ),
            (
                "405 health",
                send(Request::delete("/health").body(Body::empty()).unwrap()).await,
            ),
            (
                "400 oversized body",
                send(json_request("POST", "/users", oversized)).await,
            ),
            (
                "422",
                send(json_request(
                    "POST",
                    "/users",
                    json!({
                        "name": "",
                        "email": "dora@example.com",
                        "phone": "(14) 95555-5555",
                        "document": "390.533.447-05",
                        "confirmation_channel": "email"
                    })
                    .to_string(),
                ))
                .await,
            ),
            (
                "preflight",
                send(
                    Request::builder()
                        .method("OPTIONS")
                        .uri("/partners")
                        .header("origin", "https://app.example.com")
                        .header("access-control-request-method", "POST")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await,
            ),
        ];

        let statuses: Vec<_> = answers
            .iter()
            .map(|(label, response)| (*label, response.status().as_u16()))
            .collect();
        assert_eq!(
            statuses,
            [
                ("200", 200),
                ("200 api", 200),
                ("201", 201),
                ("401", 401),
                ("401 cleared cookie", 401),
                ("403 csrf", 403),
                ("403 permission", 403),
                ("404 route", 404),
                ("404 record", 404),
                ("405 api", 405),
                ("405 health", 405),
                ("400 oversized body", 400),
                ("422", 422),
                ("preflight", 200),
            ]
        );
        for (label, response) in &answers {
            assert_hardened("", label, response.headers());
        }
    }

    #[sqlx::test]
    async fn the_429_and_the_500_carry_the_security_headers_once(pool: PgPool) {
        let api = Running::start(pool).await;
        let request = || {
            Request::post("/auth/login")
                .header("x-forwarded-for", "203.0.113.50")
                .body(Body::empty())
                .unwrap()
        };
        for _ in 0..20 {
            api.router.clone().oneshot(request()).await.unwrap();
        }

        let limited = api.router.clone().oneshot(request()).await.unwrap();
        api.pool.close().await;
        let failed = api
            .router
            .clone()
            .oneshot(
                Request::get("/me")
                    .header("cookie", "session=anything")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let unhealthy = get_path(api.router.clone(), "/health").await;

        assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(failed.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(unhealthy.status(), StatusCode::INTERNAL_SERVER_ERROR);
        for (label, response) in [
            ("429", &limited),
            ("500", &failed),
            ("500 health", &unhealthy),
        ] {
            assert_hardened("", label, response.headers());
        }
    }

    #[sqlx::test]
    async fn in_development_only_the_docs_go_without_the_content_policies(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Development),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        for path in ["/docs", "/openapi.json"] {
            let response = get_path(router.clone(), path).await;

            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert!(
                !response.headers().contains_key("content-security-policy"),
                "{path}"
            );
            assert!(
                !response
                    .headers()
                    .contains_key("cross-origin-resource-policy"),
                "{path}"
            );
            assert_eq!(response.headers()["x-content-type-options"], "nosniff");
        }
        for path in ["/health", "/permissions", "/nothing/here", "/docs/more"] {
            let response = get_path(router.clone(), path).await;

            assert_eq!(
                response.headers()["content-security-policy"],
                "default-src 'none'; frame-ancestors 'none'",
                "{path}"
            );
            assert_eq!(
                response.headers()["cross-origin-resource-policy"],
                "same-site",
                "{path}"
            );
            assert!(
                !response.headers().contains_key("strict-transport-security"),
                "{path}"
            );
        }
    }

    #[sqlx::test]
    async fn in_production_the_docs_paths_are_plain_404s_with_the_content_policies(pool: PgPool) {
        let router = build(
            pool,
            &config(Environment::Production),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();

        for path in ["/docs", "/openapi.json"] {
            let response = get_path(router.clone(), path).await;

            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
            assert_hardened(path, "production docs", response.headers());
        }
    }

    #[sqlx::test]
    async fn the_session_and_the_audit_keep_the_address_the_proxy_appended(pool: PgPool) {
        let api = Running::start(pool).await;
        let forwarded = |path: &str, chain: &str, body: Value| {
            Request::post(path)
                .header("content-type", "application/json")
                .header("x-forwarded-for", chain)
                .body(Body::from(body.to_string()))
                .unwrap()
        };
        let sign_up = api
            .router
            .clone()
            .oneshot(forwarded(
                "/users",
                "7.7.7.7, 203.0.113.50",
                json!({
                    "name": "Dora",
                    "email": "dora@example.com",
                    "phone": "(14) 95555-5555",
                    "document": "390.533.447-05",
                    "confirmation_channel": "email"
                }),
            ))
            .await
            .unwrap();
        assert_eq!(sign_up.status(), StatusCode::CREATED);
        let code = api.sent_code().await;

        let login = api
            .router
            .clone()
            .oneshot(forwarded(
                "/auth/sessions",
                "6.6.6.6, 5.5.5.5, 203.0.113.51",
                json!({ "contact": "dora@example.com", "code": code }),
            ))
            .await
            .unwrap();

        assert_eq!(login.status(), StatusCode::CREATED);
        let session_ip: Option<String> = api.after_delivery("SELECT ip FROM auth.sessions").await;
        let audited: Vec<String> = sqlx::query_scalar(
            "SELECT ip FROM audit.request_records
             WHERE route IN ('/users', '/auth/sessions') ORDER BY route",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();
        assert_eq!(session_ip.as_deref(), Some("203.0.113.51"));
        assert_eq!(audited, ["203.0.113.51", "203.0.113.50"]);
    }

    const MCP_URL: &str = "https://mcp.example.com/mcp";
    const MCP_SECRET: &str = "an-introspection-secret-of-32-chars!!";
    const CLIENT_ID: &str = "https://claude.ai/oauth/mcp-oauth-client-metadata";
    const REDIRECT_URI: &str = "https://claude.ai/api/mcp/auth_callback";
    const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

    fn assistant_config(resource: &str) -> Config {
        Config {
            assistant: Some(auth::AssistantSettings {
                issuer: "https://api.example.com".to_string(),
                app_url: "https://app.example.com".to_string(),
                resource: resource.to_string(),
                redirect_uris: vec![REDIRECT_URI.to_string()],
                introspection_secret: MCP_SECRET.to_string(),
                multi_company: true,
            }),
            ..config(Environment::Production)
        }
    }

    async fn send_form(
        router: &Router,
        path: &str,
        authorization: Option<&str>,
        form: &[(&str, &str)],
    ) -> (StatusCode, Value) {
        let mut builder =
            Request::post(path).header("content-type", "application/x-www-form-urlencoded");
        if let Some(authorization) = authorization {
            builder = builder.header("authorization", authorization);
        }
        let response = router
            .clone()
            .oneshot(
                builder
                    .body(Body::from(serde_urlencoded::to_string(form).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn mcp_get(
        router: &Router,
        path: &str,
        token: &str,
        secret: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::get(path).header("authorization", format!("Bearer {token}"));
        if let Some(secret) = secret {
            builder = builder.header("x-mcp-secret", secret);
        }
        let response = router
            .clone()
            .oneshot(builder.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    struct Connected {
        api: Running,
        session: String,
        company: String,
        access: String,
    }

    async fn connect_assistant(pool: PgPool) -> Connected {
        connect_assistant_with(pool, "read").await
    }

    async fn connect_assistant_with(pool: PgPool, scope: &str) -> Connected {
        connect_assistant_on(pool, scope, gateways()).await
    }

    fn with_fiscal() -> Gateways {
        Gateways {
            fiscal: Some(
                fiscal::FiscalGateways::with_engines(
                    Arc::new(fiscal::FakeNfeGateway::authorizing()),
                    [7; 32],
                )
                .unwrap(),
            ),
            ..gateways()
        }
    }

    async fn connect_assistant_on(pool: PgPool, scope: &str, gateways: Gateways) -> Connected {
        let stored = scope;
        let scope = if scope == "partners_titles" {
            "read"
        } else {
            scope
        };
        let api = Running::start_with_gateways(pool, assistant_config(MCP_URL), gateways).await;
        let session = api.sign_up_and_log_in().await;
        let company = api.company_of(&session).await;
        let (status, _, body) = api
            .call(
                "PUT",
                "/company/assistant",
                Some(&session),
                Some(&company),
                Some(json!({ "enabled": true })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");

        let query = serde_urlencoded::to_string([
            ("response_type", "code"),
            ("client_id", CLIENT_ID),
            ("redirect_uri", REDIRECT_URI),
            ("state", "xyz"),
            ("code_challenge", CHALLENGE),
            ("code_challenge_method", "S256"),
            ("scope", "read full"),
            ("resource", MCP_URL),
        ])
        .unwrap();
        let response = api
            .router
            .clone()
            .oneshot(
                Request::get(format!("/oauth/authorize?{query}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        let request = response.headers()["location"]
            .to_str()
            .unwrap()
            .strip_prefix("https://app.example.com/conectar-assistente?request=")
            .unwrap()
            .to_string();

        let consent = format!("/auth/assistant/authorizations/{request}/consent");
        let response = api
            .router
            .clone()
            .oneshot(
                Request::post(&consent)
                    .header("cookie", format!("session={session}"))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "company_id": company, "scope": scope }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let (status, _, allowed) = api
            .call(
                "POST",
                &consent,
                Some(&session),
                None,
                Some(json!({ "company_id": company, "scope": scope })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{allowed}");
        let redirect_to = allowed["data"]["redirect_to"].as_str().unwrap();
        let pairs: Vec<(String, String)> =
            serde_urlencoded::from_str(redirect_to.split_once('?').unwrap().1).unwrap();
        let code = pairs
            .iter()
            .find(|(name, _)| name == "code")
            .unwrap()
            .1
            .clone();

        let (status, issued) = send_form(
            &api.router,
            "/oauth/token",
            None,
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", REDIRECT_URI),
                ("client_id", CLIENT_ID),
                ("code_verifier", VERIFIER),
                ("resource", MCP_URL),
            ],
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{issued}");
        let access = issued["access_token"].as_str().unwrap().to_string();
        sqlx::query("UPDATE auth.assistant_connections SET scope = $1")
            .bind(stored)
            .execute(&api.pool)
            .await
            .unwrap();
        sqlx::query("UPDATE auth.assistant_connection_companies SET scope = $1")
            .bind(stored)
            .execute(&api.pool)
            .await
            .unwrap();
        Connected {
            api,
            session,
            company,
            access,
        }
    }

    async fn mcp_send(
        router: &Router,
        method: &str,
        path: &str,
        access: &str,
        confirmation: Option<&str>,
        body: &Value,
    ) -> (StatusCode, Value) {
        let response = mcp_answer(router, method, path, access, confirmation, body).await;
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn mcp_answer(
        router: &Router,
        method: &str,
        path: &str,
        access: &str,
        confirmation: Option<&str>,
        body: &Value,
    ) -> Response {
        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", format!("Bearer {access}"))
            .header("x-mcp-secret", MCP_SECRET)
            .header("content-type", "application/json");
        if let Some(confirmation) = confirmation {
            builder = builder.header("assistant-confirmation", confirmation);
        }
        router
            .clone()
            .oneshot(builder.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap()
    }

    fn new_partner(name: &str, document: &str) -> Value {
        json!({ "name": name, "phone": "(14) 98888-7777", "document": document, "types": ["producer"] })
    }

    async fn preview(
        router: &Router,
        access: &str,
        items: &[(&str, &str, Value)],
    ) -> (String, String) {
        let items: Vec<Value> = items
            .iter()
            .map(|(method, path, body)| json!({ "method": method, "path": path, "body": body }))
            .collect();
        let (status, issued) = mcp_send(
            router,
            "POST",
            "/assistant/confirmations",
            access,
            None,
            &json!({ "tool": "party_preview_partners", "items": items }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{issued}");
        (
            issued["data"]["confirmation"].as_str().unwrap().to_string(),
            issued["data"]["batch_sha256"].as_str().unwrap().to_string(),
        )
    }

    async fn partners_named(pool: &PgPool, name: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM party.partners WHERE name = $1")
            .bind(name)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test]
    async fn an_assistant_write_runs_only_a_previewed_item_once_and_is_recorded_via_the_assistant(
        pool: PgPool,
    ) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "partners_titles").await;
        let ana = new_partner("Ana Produtora", "529.982.247-25");
        let bia = new_partner("Bia Produtora", "111.444.777-35");

        let (status, _) = mcp_send(&api.router, "POST", "/partners", &access, None, &ana).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(partners_named(&api.pool, "Ana Produtora").await, 0);

        let (token, batch) = preview(
            &api.router,
            &access,
            &[
                ("POST", "/partners", ana.clone()),
                ("POST", "/partners", bia.clone()),
            ],
        )
        .await;
        assert_eq!(partners_named(&api.pool, "Ana Produtora").await, 0);
        let first = format!("{token}; item=0; batch={batch}");
        let (status, created) = mcp_send(
            &api.router,
            "POST",
            "/partners",
            &access,
            Some(&first),
            &ana,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let (status, again) = mcp_send(
            &api.router,
            "POST",
            "/partners",
            &access,
            Some(&first),
            &ana,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(again, json!({ "data": { "id": created["data"]["id"] } }));
        let stored: Value = sqlx::query_scalar(
            "SELECT response FROM auth.assistant_confirmation_items WHERE index = 0",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(stored, again);
        assert_eq!(partners_named(&api.pool, "Ana Produtora").await, 1);

        let second = format!("{token}; item=1; batch={batch}");
        let (status, _) = mcp_send(
            &api.router,
            "POST",
            "/partners",
            &access,
            Some(&second),
            &bia,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        let (status, replayed) = mcp_send(
            &api.router,
            "POST",
            "/partners",
            &access,
            Some(&first),
            &ana,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(replayed, again);
        assert_eq!(partners_named(&api.pool, "Ana Produtora").await, 1);
        let (status, used) = mcp_send(
            &api.router,
            "POST",
            "/partners",
            &access,
            Some(&first),
            &bia,
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(used["error"]["code"], "confirmation_used");

        api.dispatcher.deliver_pending().await;
        let connection: Option<Uuid> = sqlx::query_scalar(
            "SELECT assistant_connection_id FROM audit.change_records
             WHERE entity_id = $1",
        )
        .bind(
            created["data"]["id"]
                .as_str()
                .unwrap()
                .parse::<Uuid>()
                .unwrap(),
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert!(connection.is_some());
    }

    #[sqlx::test]
    async fn a_changed_expired_or_foreign_confirmation_writes_nothing(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "partners_titles").await;
        let ana = new_partner("Ana Produtora", "529.982.247-25");
        let (token, batch) =
            preview(&api.router, &access, &[("POST", "/partners", ana.clone())]).await;
        let header = format!("{token}; item=0; batch={batch}");

        let changed = new_partner("Ana Mudada", "529.982.247-25");
        let (status, body) = mcp_send(
            &api.router,
            "POST",
            "/partners",
            &access,
            Some(&header),
            &changed,
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["code"], "confirmation_changed");
        assert_eq!(
            body["error"]["message"],
            "O lote mudou depois da prévia. Gere uma nova prévia."
        );

        let foreign = format!("scc_{}; item=0; batch={batch}", "x".repeat(43));
        let (status, body) = mcp_send(
            &api.router,
            "POST",
            "/partners",
            &access,
            Some(&foreign),
            &ana,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, unknown_confirmation());

        sqlx::query(
            "UPDATE auth.assistant_confirmations SET expires_at = now() - interval '1 second'",
        )
        .execute(&api.pool)
        .await
        .unwrap();
        let (status, body) = mcp_send(
            &api.router,
            "POST",
            "/partners",
            &access,
            Some(&header),
            &ana,
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["code"], "confirmation_expired");
        assert_eq!(partners_named(&api.pool, "Ana Produtora").await, 0);
        assert_eq!(partners_named(&api.pool, "Ana Mudada").await, 0);
    }

    fn unknown_confirmation() -> Value {
        json!({ "error": { "code": "confirmation_unknown", "message": "Registro não encontrado." } })
    }

    #[sqlx::test]
    async fn a_batch_sent_again_after_the_expiry_answers_each_item_and_writes_nothing(
        pool: PgPool,
    ) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "partners_titles").await;
        let partners = [
            new_partner("Ana Produtora", "529.982.247-25"),
            new_partner("Bia Produtora", "111.444.777-35"),
            new_partner("Caio Produtor", "123.456.789-09"),
        ];
        let items: Vec<_> = partners
            .iter()
            .map(|partner| ("POST", "/partners", partner.clone()))
            .collect();
        let (token, batch) = preview(&api.router, &access, &items).await;
        let send = |index: usize| {
            let header = format!("{token}; item={index}; batch={batch}");
            let (router, access, partner) = (&api.router, &access, &partners[index]);
            async move { mcp_send(router, "POST", "/partners", access, Some(&header), partner).await }
        };
        let (status, created) = send(0).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        sqlx::query(
            "UPDATE auth.assistant_confirmation_items
             SET state = 'running', started_at = now() - interval '10 minutes' WHERE index = 1",
        )
        .execute(&api.pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE auth.assistant_confirmations SET expires_at = now() - interval '1 second'",
        )
        .execute(&api.pool)
        .await
        .unwrap();
        let expiry = "SELECT expires_at FROM auth.assistant_confirmations";
        let expires_at: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(expiry)
            .fetch_one(&api.pool)
            .await
            .unwrap();

        let (done, replayed) = send(0).await;
        let (unconfirmed, running) = send(1).await;
        let (expired, pending) = send(2).await;
        let changed_batch = format!("{token}; item=0; batch={}", "0".repeat(64));
        let (changed, refused) = mcp_send(
            &api.router,
            "POST",
            "/partners",
            &access,
            Some(&changed_batch),
            &partners[0],
        )
        .await;

        assert_eq!(changed, StatusCode::CONFLICT);
        assert_eq!(refused["error"]["code"], "confirmation_changed");
        assert_eq!(
            refused["error"]["message"],
            "O lote mudou depois da prévia e parte dele já foi gravada. Confira o que foi gravado e gere uma nova prévia só do que falta."
        );
        assert_eq!(done, StatusCode::CREATED);
        assert_eq!(replayed, json!({ "data": { "id": created["data"]["id"] } }));
        assert_eq!(unconfirmed, StatusCode::CONFLICT);
        assert_eq!(running["error"]["code"], "confirmation_unconfirmed");
        assert_eq!(expired, StatusCode::CONFLICT);
        assert_eq!(pending["error"]["code"], "confirmation_expired");
        for (name, count) in [
            ("Ana Produtora", 1),
            ("Bia Produtora", 0),
            ("Caio Produtor", 0),
        ] {
            assert_eq!(partners_named(&api.pool, name).await, count, "{name}");
        }
        let kept: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(expiry)
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(kept, expires_at);

        sqlx::query("UPDATE party.members SET role = 'restricted'")
            .execute(&api.pool)
            .await
            .unwrap();
        let (status, refused) = send(0).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
        assert_eq!(refused["error"]["code"], "forbidden");

        sqlx::query("DELETE FROM auth.assistant_confirmations")
            .execute(&api.pool)
            .await
            .unwrap();
        sqlx::query("UPDATE party.members SET role = 'owner'")
            .execute(&api.pool)
            .await
            .unwrap();
        let (status, unknown) = send(0).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(unknown, unknown_confirmation());
    }

    #[sqlx::test]
    async fn a_batch_of_a_hundred_finishes_under_one_confirmation_and_leaves_the_minute_free(
        pool: PgPool,
    ) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "partners_titles").await;
        let mut items: Vec<_> = (0..100)
            .map(|index| {
                let mut partner = new_partner(&format!("Produtor {index}"), "");
                partner["document"] = Value::Null;
                partner["person_kind"] = json!("individual");
                ("POST", "/partners", partner)
            })
            .collect();
        let (token, batch) = preview(&api.router, &access, &items).await;

        for (index, (method, path, body)) in items.iter().enumerate() {
            let header = format!("{token}; item={index}; batch={batch}");
            let (status, created) =
                mcp_send(&api.router, method, path, &access, Some(&header), body).await;
            assert_eq!(status, StatusCode::CREATED, "{index}: {created}");
        }

        let (_, _, first) = items.remove(0);
        let invented = format!("scc_{}; item=0; batch={batch}", "0".repeat(64));
        let mut unknown = 0;
        loop {
            let (status, answer) = mcp_send(
                &api.router,
                "POST",
                "/partners",
                &access,
                Some(&invented),
                &first,
            )
            .await;
            if status == StatusCode::TOO_MANY_REQUESTS {
                break;
            }
            assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");
            unknown += 1;
            assert!(unknown < 60, "an unknown confirmation counts as a call");
        }
        assert!(unknown > 50, "{unknown}");
        let header = format!("{token}; item=0; batch={batch}");
        let (status, _) = mcp_send(
            &api.router,
            "POST",
            "/partners",
            &access,
            Some(&header),
            &first,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
    }

    #[sqlx::test]
    async fn only_a_repeated_answer_carries_the_mark_that_spends_no_budget(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "partners_titles").await;
        let ana = new_partner("Ana Produtora", "529.982.247-25");
        let (token, batch) =
            preview(&api.router, &access, &[("POST", "/partners", ana.clone())]).await;
        let header = format!("{token}; item=0; batch={batch}");

        let mut marked = Vec::new();
        for _ in 0..2 {
            let answer = mcp_answer(
                &api.router,
                "POST",
                "/partners",
                &access,
                Some(&header),
                &ana,
            )
            .await;
            assert_eq!(answer.status(), StatusCode::CREATED);
            marked.push(
                answer
                    .extensions()
                    .get::<crate::middleware::Replayed>()
                    .is_some(),
            );
        }

        assert_eq!(marked, [false, true]);
    }

    #[sqlx::test]
    async fn another_connection_s_confirmation_counts_in_the_minute(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "partners_titles").await;
        let ana = new_partner("Ana Produtora", "529.982.247-25");
        let (token, batch) =
            preview(&api.router, &access, &[("POST", "/partners", ana.clone())]).await;
        let header = format!("{token}; item=0; batch={batch}");
        sqlx::query("UPDATE auth.assistant_confirmations SET connection_id = gen_random_uuid()")
            .execute(&api.pool)
            .await
            .unwrap();

        let mut statuses = Vec::new();
        for _ in 0..61 {
            let (status, _) = mcp_send(
                &api.router,
                "POST",
                "/partners",
                &access,
                Some(&header),
                &ana,
            )
            .await;
            statuses.push(status);
        }

        assert_eq!(statuses[0], StatusCode::NOT_FOUND);
        assert_eq!(statuses[60], StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(partners_named(&api.pool, "Ana Produtora").await, 0);
    }

    #[sqlx::test]
    async fn concurrent_repeats_of_an_item_write_it_once(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "partners_titles").await;
        let ana = new_partner("Ana Produtora", "529.982.247-25");
        let (token, batch) =
            preview(&api.router, &access, &[("POST", "/partners", ana.clone())]).await;
        let header = format!("{token}; item=0; batch={batch}");

        let (first, second) = tokio::join!(
            mcp_send(
                &api.router,
                "POST",
                "/partners",
                &access,
                Some(&header),
                &ana
            ),
            mcp_send(
                &api.router,
                "POST",
                "/partners",
                &access,
                Some(&header),
                &ana
            ),
        );

        let statuses = [first.0, second.0];
        assert!(statuses.contains(&StatusCode::CREATED), "{statuses:?}");
        assert!(
            statuses
                .iter()
                .all(|status| [StatusCode::CREATED, StatusCode::CONFLICT].contains(status)),
            "{statuses:?}"
        );
        assert_eq!(partners_named(&api.pool, "Ana Produtora").await, 1);
    }

    #[sqlx::test]
    async fn the_assistant_never_registers_or_bills_an_employee(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "partners_titles").await;
        let (status, _, employee) = api
            .call(
                "POST",
                "/partners",
                Some(&session),
                Some(&company),
                Some(json!({
                    "name": "Zé Funcionário", "phone": "(14) 98888-7777",
                    "document": "111.444.777-35", "types": ["employee"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{employee}");
        let employee_id = employee["data"]["id"].as_str().unwrap().to_string();
        let mut hired = new_partner("Novo Funcionário", "529.982.247-25");
        hired["types"] = json!(["employee"]);
        let title = json!({
            "kind": "payable", "partner_id": employee_id, "description": "Salário",
            "category_id": Uuid::now_v7(), "installments": [{ "due_on": "2026-11-05", "amount": 100 }]
        });
        let edit = json!({ "phone": "(14) 97777-6666" });
        let cases = [
            ("POST", "/partners".to_string(), hired),
            ("PATCH", format!("/partners/{employee_id}"), edit),
            ("POST", "/titles".to_string(), title),
        ];

        for (method, path, body) in &cases {
            let (token, batch) = preview(
                &api.router,
                &access,
                &[(method, path.as_str(), body.clone())],
            )
            .await;
            let header = format!("{token}; item=0; batch={batch}");
            let (status, answer) =
                mcp_send(&api.router, method, path, &access, Some(&header), body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {answer}");
        }
        assert_eq!(partners_named(&api.pool, "Novo Funcionário").await, 0);
        let titles: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.titles")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(titles, 0);
        let pending: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_confirmation_items WHERE state = 'pending'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(pending, 3);
    }

    async fn confirmed_send(
        api: &Running,
        access: &str,
        method: &str,
        path: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let (token, batch) = preview(&api.router, access, &[(method, path, body.clone())]).await;
        let header = format!("{token}; item=0; batch={batch}");
        mcp_send(&api.router, method, path, access, Some(&header), &body).await
    }

    async fn send_with_another_item_s_confirmation(
        api: &Running,
        access: &str,
        method: &str,
        path: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let (token, batch) = preview(
            &api.router,
            access,
            &[("POST", "/partners", json!({ "name": "Ana" }))],
        )
        .await;
        let header = format!("{token}; item=0; batch={batch}");
        mcp_send(&api.router, method, path, access, Some(&header), &body).await
    }

    #[sqlx::test]
    async fn the_assistant_never_sets_an_employee_as_the_payee_of_a_payee_less_title(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "partners_titles").await;
        let (status, _, employee) = api
            .call(
                "POST",
                "/partners",
                Some(&session),
                Some(&company),
                Some(json!({
                    "name": "Zé Funcionário", "phone": "(14) 98888-7777",
                    "document": "111.444.777-35", "types": ["employee"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{employee}");
        let (_, _, categories) = api
            .call(
                "GET",
                "/categories?per_page=100",
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        let category = categories["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|category| category["name"] == "Energia")
            .unwrap()["id"]
            .clone();
        let (status, _, title) = api
            .call(
                "POST",
                "/titles",
                Some(&session),
                Some(&company),
                Some(json!({
                    "kind": "payable", "description": "Energia", "category_id": category,
                    "installments": [{ "due_on": "2026-11-05", "amount": 100 }]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{title}");
        let id = title["data"]["id"].as_str().unwrap();
        let employee_id = employee["data"]["id"].as_str().unwrap();

        for spelling in [employee_id.to_string(), employee_id.to_uppercase()] {
            let (status, answer) = confirmed_send(
                &api,
                &access,
                "PATCH",
                &format!("/titles/{id}"),
                json!({ "partner_id": spelling, "version": title["data"]["version"] }),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        }
        let partner: Option<Uuid> =
            sqlx::query_scalar("SELECT partner_id FROM finance.titles WHERE id = $1::uuid")
                .bind(id)
                .fetch_one(&api.pool)
                .await
                .unwrap();
        assert_eq!(partner, None);
    }

    #[sqlx::test]
    async fn the_assistant_never_edits_an_employee_s_title(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "partners_titles").await;
        let (status, _, employee) = api
            .call(
                "POST",
                "/partners",
                Some(&session),
                Some(&company),
                Some(json!({
                    "name": "Zé Funcionário", "phone": "(14) 98888-7777",
                    "document": "111.444.777-35", "types": ["employee"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{employee}");
        let (_, _, categories) = api
            .call(
                "GET",
                "/categories?per_page=100",
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        let category = categories["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|category| category["name"] == "Energia")
            .unwrap()["id"]
            .clone();
        let (status, _, title) = api
            .call(
                "POST",
                "/titles",
                Some(&session),
                Some(&company),
                Some(json!({
                    "kind": "payable", "partner_id": employee["data"]["id"], "description": "Adiantamento",
                    "category_id": category,
                    "installments": [{ "due_on": "2026-11-05", "amount": 100 }]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{title}");
        let id = title["data"]["id"].as_str().unwrap();

        let (status, answer) = confirmed_send(
            &api,
            &access,
            "PATCH",
            &format!("/titles/{id}"),
            json!({ "description": "Mudado pelo assistente", "version": title["data"]["version"] }),
        )
        .await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        let description: String =
            sqlx::query_scalar("SELECT description FROM finance.titles WHERE id = $1::uuid")
                .bind(id)
                .fetch_one(&api.pool)
                .await
                .unwrap();
        assert_eq!(description, "Adiantamento");
    }

    #[sqlx::test]
    async fn the_full_assistant_never_writes_an_employee_or_a_payroll_title_or_settles_one(
        pool: PgPool,
    ) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "full").await;
        let call = |method: &'static str, path: String, body: Value| {
            let (api, session, company) = (&api, &session, &company);
            async move {
                let (status, _, answer) = api
                    .call(method, &path, Some(session), Some(company), Some(body))
                    .await;
                assert!(status.is_success(), "{path} {answer}");
                answer
            }
        };
        let employee = call(
            "POST",
            "/partners".to_string(),
            json!({
                "name": "Zé Funcionário", "phone": "(14) 98888-7777",
                "document": "111.444.777-35", "types": ["employee"]
            }),
        )
        .await;
        let employee_id = employee["data"]["id"].as_str().unwrap().to_string();
        let (_, _, categories) = api
            .call(
                "GET",
                "/categories?per_page=100",
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        let category_named = |name: &str| {
            categories["data"]
                .as_array()
                .unwrap()
                .iter()
                .find(|category| category["name"] == name)
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (energy, salaries) = (category_named("Energia"), category_named("Salários"));
        call(
            "PATCH",
            format!("/categories/{salaries}"),
            json!({ "is_payroll": true }),
        )
        .await;
        let title = |partner: Option<&str>, description: &str, category: &str| {
            json!({
                "kind": "payable", "partner_id": partner, "description": description,
                "category_id": category, "installments": [{ "due_on": "2026-11-05", "amount": 100 }]
            })
        };
        let employee_title = call(
            "POST",
            "/titles".to_string(),
            title(Some(&employee_id), "Adiantamento", &energy),
        )
        .await;
        let payroll_title = call(
            "POST",
            "/titles".to_string(),
            title(None, "INSS da folha", &salaries),
        )
        .await;
        let energy_title = call(
            "POST",
            "/titles".to_string(),
            title(None, "Conta de luz", &energy),
        )
        .await;
        let settle = |title: &Value| {
            json!({
                "title_id": title["data"]["id"], "version": title["data"]["version"],
                "installment_number": 1, "account_id": Uuid::now_v7(), "amount": 100,
                "settled_on": "2026-11-05"
            })
        };
        let edit = |title: &Value| json!({ "description": "Mudado pelo assistente", "version": title["data"]["version"] });
        let path_of = |title: &Value| format!("/titles/{}", title["data"]["id"].as_str().unwrap());
        let account = call(
            "POST",
            "/accounts".to_string(),
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
        let transaction = |category: &str| {
            json!({
                "account_id": account["data"]["id"], "direction": "out", "amount": 100,
                "occurred_on": "2026-01-05", "description": "Pagamento", "category_id": category
            })
        };
        let input_purchase = |category: &str| {
            json!({
                "supplier_id": Uuid::now_v7(), "purchased_on": "2026-11-05",
                "category_id": category,
                "items": [{ "product_id": Uuid::now_v7(), "quantity": 10, "cost": 100 }],
                "installments": [{ "due_on": "2026-11-05", "amount": 100 }]
            })
        };
        let cost_items = |categories: &[&str]| {
            let items: Vec<Value> = categories
                .iter()
                .map(|category| json!({ "category_id": category, "share": 80 }))
                .collect();
            json!({ "items": items })
        };
        let cases = [
            (
                "PUT",
                "/drying/cost-items".to_string(),
                cost_items(&[&energy, &salaries]),
            ),
            (
                "PATCH",
                format!("/partners/{employee_id}"),
                json!({ "phone": "(14) 97777-6666" }),
            ),
            (
                "POST",
                "/titles".to_string(),
                title(Some(&employee_id), "Salário", &energy),
            ),
            ("PATCH", path_of(&employee_title), edit(&employee_title)),
            ("PATCH", path_of(&payroll_title), edit(&payroll_title)),
            ("POST", "/settlements".to_string(), settle(&employee_title)),
            ("POST", "/settlements".to_string(), settle(&payroll_title)),
            (
                "POST",
                "/input-purchases".to_string(),
                input_purchase(&salaries),
            ),
            ("POST", "/transactions".to_string(), transaction(&salaries)),
        ];

        for (method, path, body) in cases {
            let (status, answer) = confirmed_send(&api, &access, method, &path, body.clone()).await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{method} {path} {body} {answer}"
            );
            assert_eq!(answer["error"]["code"], "forbidden", "{answer}");
        }
        let (status, answer) = confirmed_send(
            &api,
            &access,
            "PATCH",
            &path_of(&energy_title),
            edit(&energy_title),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let (status, answer) = confirmed_send(
            &api,
            &access,
            "POST",
            "/input-purchases",
            input_purchase(&energy),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");
        for (method, path, body) in [
            ("POST", "/transactions", transaction(&energy)),
            ("PUT", "/drying/cost-items", cost_items(&[&energy])),
        ] {
            let (status, answer) = confirmed_send(&api, &access, method, path, body).await;
            assert!(status.is_success(), "{method} {status} {answer}");
        }
        let recorded: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.transactions")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(recorded, 1);
        let changed: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.titles WHERE description = 'Mudado pelo assistente'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(changed, 1);
        let settlements: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.settlements")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(settlements, 0);
    }

    #[sqlx::test]
    async fn the_assistant_never_changes_a_manual_transaction_in_a_payroll_category(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "full").await;
        let call = |method: &'static str, path: String, body: Option<Value>| {
            let (api, session, company) = (&api, &session, &company);
            async move {
                let (status, _, answer) = api
                    .call(method, &path, Some(session), Some(company), body)
                    .await;
                assert!(status.is_success(), "{path} {answer}");
                answer
            }
        };
        let categories = call("GET", "/categories?per_page=100".to_string(), None).await;
        let category_named = |name: &str| {
            categories["data"]
                .as_array()
                .unwrap()
                .iter()
                .find(|category| category["name"] == name)
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (energy, salaries) = (category_named("Energia"), category_named("Salários"));
        call(
            "PATCH",
            format!("/categories/{salaries}"),
            Some(json!({ "is_payroll": true })),
        )
        .await;
        let account = call(
            "POST",
            "/accounts".to_string(),
            Some(json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" })),
        )
        .await;
        let register = |category: String| {
            call(
                "POST",
                "/transactions".to_string(),
                Some(json!({
                    "account_id": account["data"]["id"], "direction": "out", "amount": 100,
                    "occurred_on": "2026-01-05", "description": "Pagamento",
                    "category_id": category
                })),
            )
        };
        let payroll = register(salaries).await;
        let open = register(energy).await;

        let (status, listed) = mcp_get(
            &api.router,
            "/assistant/employees",
            &access,
            Some(MCP_SECRET),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        assert_eq!(listed["payroll_record_ids"], json!([payroll["data"]["id"]]));
        assert_eq!(listed["has_payroll_titles"], false);

        for (transaction, refused) in [(&payroll, true), (&open, false)] {
            let path = format!(
                "/transactions/{}",
                transaction["data"]["id"].as_str().unwrap()
            );
            let reversal = json!({ "reason": "Lançado em duplicidade." });
            let (status, answer) = confirmed_send(&api, &access, "DELETE", &path, reversal).await;
            assert_eq!(
                status == StatusCode::FORBIDDEN,
                refused,
                "{status} {answer}"
            );
            assert_eq!(status.is_success(), !refused, "{status} {answer}");
        }
    }

    #[sqlx::test]
    async fn the_full_assistant_never_removes_an_employee_or_the_title_of_one(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "full").await;
        let (_, _, employee) = api
            .call(
                "POST",
                "/partners",
                Some(&session),
                Some(&company),
                Some(json!({
                    "name": "Zé Funcionário", "phone": "(14) 98888-7777",
                    "document": "111.444.777-35", "types": ["employee"]
                })),
            )
            .await;
        let employee_id = employee["data"]["id"].as_str().unwrap().to_string();
        let (status, answer) = confirmed_send(
            &api,
            &access,
            "DELETE",
            &format!("/partners/{employee_id}"),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        let removed: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.partners WHERE id = $1::uuid AND deleted_at IS NOT NULL",
        )
        .bind(&employee_id)
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(removed, 0);
    }

    #[sqlx::test]
    async fn the_full_assistant_never_reverses_a_settlement_of_an_employee_or_payroll_title(
        pool: PgPool,
    ) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "full").await;
        let call = |method: &'static str, path: String, body: Value| {
            let (api, session, company) = (&api, &session, &company);
            async move {
                let (status, _, answer) = api
                    .call(method, &path, Some(session), Some(company), Some(body))
                    .await;
                assert!(status.is_success(), "{path} {answer}");
                answer
            }
        };
        let account = call(
            "POST",
            "/accounts".to_string(),
            json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
        let employee = call(
            "POST",
            "/partners".to_string(),
            json!({
                "name": "Zé Funcionário", "phone": "(14) 98888-7777",
                "document": "111.444.777-35", "types": ["employee"]
            }),
        )
        .await;
        let employee_id = employee["data"]["id"].as_str().unwrap().to_string();
        let (_, _, categories) = api
            .call(
                "GET",
                "/categories?per_page=100",
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        let category_named = |name: &str| {
            categories["data"]
                .as_array()
                .unwrap()
                .iter()
                .find(|category| category["name"] == name)
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (energy, salaries) = (category_named("Energia"), category_named("Salários"));
        call(
            "PATCH",
            format!("/categories/{salaries}"),
            json!({ "is_payroll": true }),
        )
        .await;
        let mut settlements = Vec::new();
        for (partner, description, category) in [
            (Some(employee_id.as_str()), "Adiantamento", &energy),
            (None, "INSS da folha", &salaries),
            (None, "Conta de luz", &energy),
        ] {
            let title = call(
                "POST",
                "/titles".to_string(),
                json!({
                    "kind": "payable", "partner_id": partner, "description": description,
                    "category_id": category, "installments": [{ "due_on": "2026-11-05", "amount": 100 }]
                }),
            )
            .await;
            let settlement = call(
                "POST",
                "/settlements".to_string(),
                json!({
                    "title_id": title["data"]["id"], "installment_number": 1,
                    "account_id": account["data"]["id"], "amount": 100, "settled_on": "2026-11-05"
                }),
            )
            .await;
            settlements.push(settlement["data"]["id"].as_str().unwrap().to_string());
        }
        let reversal = json!({ "reason": "Lançada em duplicidade." });

        for settlement in &settlements[..2] {
            let path = format!("/settlements/{settlement}");
            let (status, answer) =
                confirmed_send(&api, &access, "DELETE", &path, reversal.clone()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {answer}");
            assert_eq!(answer["error"]["code"], "forbidden", "{answer}");
        }
        let (status, answer) = confirmed_send(
            &api,
            &access,
            "DELETE",
            &format!("/settlements/{}", settlements[2]),
            reversal,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let untouched: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.settlements
             WHERE settled_on = '2026-11-05' AND deleted_at IS NULL",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(untouched, 2);
    }

    #[sqlx::test]
    async fn the_full_assistant_never_classifies_payroll_links_it_or_names_an_employee_anywhere(
        pool: PgPool,
    ) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "full").await;
        let call = |method: &'static str, path: String, body: Value| {
            let (api, session, company) = (&api, &session, &company);
            async move {
                let (status, _, answer) = api
                    .call(method, &path, Some(session), Some(company), Some(body))
                    .await;
                assert!(status.is_success(), "{path} {answer}");
                answer
            }
        };
        let employee = call(
            "POST",
            "/partners".to_string(),
            json!({
                "name": "Zé Funcionário", "phone": "(14) 98888-7777",
                "document": "111.444.777-35", "types": ["employee"]
            }),
        )
        .await;
        let employee_id = employee["data"]["id"].as_str().unwrap().to_string();
        let (_, _, categories) = api
            .call(
                "GET",
                "/categories?per_page=100",
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        let category_named = |name: &str| {
            categories["data"]
                .as_array()
                .unwrap()
                .iter()
                .find(|category| category["name"] == name)
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (energy, salaries) = (category_named("Energia"), category_named("Salários"));
        call(
            "PATCH",
            format!("/categories/{salaries}"),
            json!({ "is_payroll": true }),
        )
        .await;
        let title = |description: &str, category: &str| {
            json!({
                "kind": "payable", "description": description, "category_id": category,
                "installments": [{ "due_on": "2026-11-05", "amount": 100 }]
            })
        };
        let payroll_title = call("POST", "/titles".to_string(), title("INSS", &salaries)).await;
        let energy_title = call("POST", "/titles".to_string(), title("Luz", &energy)).await;
        let energy_title_id = energy_title["data"]["id"].as_str().unwrap();
        let cases = [
            (
                "PATCH",
                format!("/categories/{energy}"),
                json!({ "is_payroll": true }),
            ),
            (
                "PATCH",
                format!("/categories/{salaries}"),
                json!({ "is_payroll": false }),
            ),
            ("POST", "/titles".to_string(), title("FGTS", &salaries)),
            (
                "PATCH",
                format!("/titles/{energy_title_id}"),
                json!({ "category_id": salaries, "version": energy_title["data"]["version"] }),
            ),
            (
                "POST",
                format!("/documents/{}/links", Uuid::now_v7()),
                json!({ "links": [{ "target": "title", "id": payroll_title["data"]["id"] }] }),
            ),
            (
                "POST",
                "/contracts".to_string(),
                json!({ "partner_id": employee_id }),
            ),
            (
                "POST",
                "/service-contracts".to_string(),
                json!({ "parties": [{ "provider": { "partner_id": employee_id } }] }),
            ),
        ];

        for (method, path, body) in cases {
            let (status, answer) = confirmed_send(&api, &access, method, &path, body.clone()).await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{method} {path} {body} {answer}"
            );
            assert_eq!(answer["error"]["code"], "forbidden", "{answer}");
        }
        let (status, answer) = confirmed_send(
            &api,
            &access,
            "PATCH",
            &format!("/categories/{energy}"),
            json!({ "name": "Energia elétrica" }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let payroll_categories: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM finance.categories WHERE is_payroll ORDER BY name",
        )
        .fetch_all(&api.pool)
        .await
        .unwrap();
        assert_eq!(payroll_categories, vec!["Salários".to_string()]);
        let titles: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.titles")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(titles, 2);
    }

    #[sqlx::test]
    async fn the_assistant_never_edits_a_former_employee_s_title_in_any_spelling(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "partners_titles").await;
        let (status, _, former) = api
            .call(
                "POST",
                "/partners",
                Some(&session),
                Some(&company),
                Some(new_partner("Rui Costa", "390.533.447-05")),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{former}");
        let former_id: Uuid = former["data"]["id"].as_str().unwrap().parse().unwrap();
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, job_title, admitted_on, terminated_on, version,
                created_at)
             VALUES ($1, $2::uuid, $3, 'registered', 'Operador', '2025-01-01', '2025-06-01', 1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(&company)
        .bind(former_id)
        .execute(&api.pool)
        .await
        .unwrap();
        let (_, _, categories) = api
            .call(
                "GET",
                "/categories?per_page=100",
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        let category = categories["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|category| category["name"] == "Energia")
            .unwrap()["id"]
            .clone();
        let (status, _, title) = api
            .call(
                "POST",
                "/titles",
                Some(&session),
                Some(&company),
                Some(json!({
                    "kind": "payable", "partner_id": former_id, "description": "Acerto",
                    "category_id": category,
                    "installments": [{ "due_on": "2026-11-05", "amount": 100 }]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{title}");
        let id = title["data"]["id"].as_str().unwrap();
        let body = json!({ "description": "Mudado", "version": title["data"]["version"] });

        for (method, path) in [
            ("PATCH", format!("/titles/{id}")),
            ("PATCH", format!("/titles/{id}?x=1")),
            ("PATCH", format!("/titles/{id}/")),
            ("patch", format!("/titles/{id}")),
            ("PATCH", format!("/titles/{}", id.to_uppercase())),
            ("PATCH", format!("/titles/{}", id.replace('-', ""))),
        ] {
            let (status, answer) =
                send_with_another_item_s_confirmation(&api, &access, method, &path, body.clone())
                    .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {answer}");
        }
        let (status, answer) =
            confirmed_send(&api, &access, "PATCH", &format!("/titles/{id}"), body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        let description: String =
            sqlx::query_scalar("SELECT description FROM finance.titles WHERE id = $1::uuid")
                .bind(id)
                .fetch_one(&api.pool)
                .await
                .unwrap();
        assert_eq!(description, "Acerto");
    }

    #[sqlx::test]
    async fn a_read_only_connection_gets_no_confirmation(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant(pool).await;

        let (status, answer) = mcp_send(
            &api.router,
            "POST",
            "/assistant/confirmations",
            &access,
            None,
            &json!({
                "tool": "party_preview_partners",
                "items": [{ "method": "POST", "path": "/partners", "body": { "name": "Ana" } }]
            }),
        )
        .await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(answer["error"]["code"], "forbidden");
        let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.assistant_confirmations")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(stored, 0);
    }

    #[sqlx::test]
    async fn the_assistant_never_edits_a_title_an_operation_generated(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "partners_titles").await;
        let (status, _, partner) = api
            .call(
                "POST",
                "/partners",
                Some(&session),
                Some(&company),
                Some(new_partner("Rui Costa", "390.533.447-05")),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{partner}");
        let (_, _, categories) = api
            .call(
                "GET",
                "/categories?per_page=100",
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        let category = categories["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|category| category["name"] == "Energia")
            .unwrap()["id"]
            .clone();
        let (status, _, title) = api
            .call(
                "POST",
                "/titles",
                Some(&session),
                Some(&company),
                Some(json!({
                    "kind": "payable", "partner_id": partner["data"]["id"], "description": "Acerto",
                    "category_id": category,
                    "installments": [{ "due_on": "2026-11-05", "amount": 100 }]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{title}");
        let id = title["data"]["id"].as_str().unwrap();
        sqlx::query(
            "UPDATE finance.titles SET origin = 'purchase', origin_id = $2 WHERE id = $1::uuid",
        )
        .bind(id)
        .bind(Uuid::now_v7())
        .execute(&api.pool)
        .await
        .unwrap();
        let body = json!({ "description": "Mudado", "version": title["data"]["version"] });

        let (status, answer) =
            confirmed_send(&api, &access, "PATCH", &format!("/titles/{id}"), body).await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        let description: String =
            sqlx::query_scalar("SELECT description FROM finance.titles WHERE id = $1::uuid")
                .bind(id)
                .fetch_one(&api.pool)
                .await
                .unwrap();
        assert_eq!(description, "Acerto");
    }

    #[sqlx::test]
    async fn a_percent_encoded_employee_id_is_still_refused(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "partners_titles").await;
        let (status, _, employee) = api
            .call(
                "POST",
                "/partners",
                Some(&session),
                Some(&company),
                Some(json!({
                    "name": "Zé Funcionário", "phone": "(14) 98888-7777",
                    "document": "111.444.777-35", "types": ["employee"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{employee}");
        let encoded = employee["data"]["id"].as_str().unwrap().replace('-', "%2D");

        let (status, answer) = send_with_another_item_s_confirmation(
            &api,
            &access,
            "PATCH",
            &format!("/partners/{encoded}"),
            json!({ "phone": "(14) 97777-6666" }),
        )
        .await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    }

    #[sqlx::test]
    async fn a_confirmation_never_opens_a_write_outside_partners_and_titles(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "partners_titles").await;

        let (status, issued) = mcp_send(
            &api.router,
            "POST",
            "/assistant/confirmations",
            &access,
            None,
            &json!({ "tool": "party_preview_partners", "items": [
                { "method": "PATCH", "path": "/me", "body": { "name": "Outro" } }
            ] }),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{issued}");

        for (method, path) in [("PATCH", "/me"), ("DELETE", "/me")] {
            let (status, answer) = send_with_another_item_s_confirmation(
                &api,
                &access,
                method,
                path,
                json!({ "name": "Outro" }),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {answer}");
        }
        let started: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_confirmation_items WHERE state <> 'pending'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(started, 0);
    }

    #[sqlx::test]
    async fn closed_routes_refuse_an_assistant_write_even_with_a_confirmation(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "partners_titles").await;
        let cases = [
            (
                "POST",
                "/integration-keys",
                json!({ "name": "k", "permissions": [] }),
            ),
            ("POST", "/members", json!({ "phone": "(14) 98888-7777" })),
            ("POST", "/employees", json!({ "name": "Zé" })),
            ("POST", "/me/contact-changes", json!({ "email": "a@b.c" })),
            (
                "DELETE",
                "/assistant-connections/0190a8a8-7b1c-7c3e-8f00-000000000001",
                Value::Null,
            ),
            ("POST", "/companies", json!({ "name": "Outra" })),
        ];

        for (method, path, body) in cases {
            let (status, answer) =
                send_with_another_item_s_confirmation(&api, &access, method, path, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {answer}");
        }
        let started: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_confirmation_items WHERE state <> 'pending'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(started, 0);
    }

    fn classified(classes: &[&str]) -> Vec<(String, String, String, bool)> {
        let lines: std::collections::BTreeMap<&str, &str> =
            include_str!("../../assistant-operations.txt")
                .lines()
                .filter(|line| !line.starts_with('#'))
                .filter_map(|line| {
                    let mut columns = line.split_whitespace();
                    Some((columns.next()?, columns.next()?))
                })
                .collect();
        let spec = serde_json::to_value(openapi::spec()).unwrap();
        let mut found = Vec::new();
        for (path, item) in spec["paths"].as_object().unwrap() {
            for (method, operation) in item.as_object().unwrap() {
                let id = operation["operationId"].as_str().unwrap();
                if classes.contains(&lines[id]) {
                    let path = path
                        .split('/')
                        .map(|segment| {
                            if segment.starts_with('{') {
                                "0190a8a8-7b1c-7c3e-8f00-000000000001"
                            } else {
                                segment
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("/");
                    found.push((
                        id.to_string(),
                        method.to_ascii_uppercase(),
                        path,
                        operation.get("requestBody").is_some(),
                    ));
                }
            }
        }
        found
    }

    fn with_fresh_limits(api: &Running) -> Router {
        build(
            api.pool.clone(),
            &assistant_config(MCP_URL),
            &gateways(),
            openapi::spec(),
        )
        .unwrap()
    }

    async fn confirmation_items_started(pool: &PgPool) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_confirmation_items WHERE state <> 'pending'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test]
    async fn every_purge_and_closed_route_refuses_a_full_owner_token_with_or_without_a_confirmation(
        pool: PgPool,
    ) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;
        let outside = ["app_health_get", "auth_assistant_introspect"];
        let routes = classified(&["purge", "closed"]);
        assert!(routes.len() > 60, "{}", routes.len());

        for (id, method, path, takes_body) in routes {
            if outside.contains(&id.as_str()) {
                continue;
            }
            let router = with_fresh_limits(&api);
            let body = if takes_body { json!({}) } else { Value::Null };
            let (status, answer) = mcp_send(&router, &method, &path, &access, None, &body).await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{id} {method} {path} {answer}"
            );
            let (token, batch) = preview(
                &router,
                &access,
                &[("POST", "/partners", json!({ "name": "Ana" }))],
            )
            .await;
            let header = format!("{token}; item=0; batch={batch}");
            let (status, answer) =
                mcp_send(&router, &method, &path, &access, Some(&header), &body).await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{id} {method} {path} {answer}"
            );
            if id.ends_with("_purge")
                && !id.starts_with("fiscal_")
                && id != "party_company_cancel_purge"
            {
                assert_eq!(
                    answer["error"]["message"],
                    "O assistente não apaga nada de forma definitiva. Para excluir de vez, faça pelo sistema.",
                    "{id}"
                );
            }
        }
        assert_eq!(confirmation_items_started(&api.pool).await, 0);
        let companies: i64 =
            sqlx::query_scalar("SELECT count(*) FROM party.companies WHERE deleted_at IS NULL")
                .fetch_one(&api.pool)
                .await
                .unwrap();
        assert_eq!(companies, 1);
    }

    #[sqlx::test]
    async fn a_purge_or_closed_operation_is_never_registered_in_a_confirmation(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;

        for (id, method, path, takes_body) in classified(&["purge", "closed", "internal"]) {
            let body = if takes_body { json!({}) } else { Value::Null };
            let (status, answer) = mcp_send(
                &with_fresh_limits(&api),
                "POST",
                "/assistant/confirmations",
                &access,
                None,
                &json!({ "tool": "preview_write", "items": [{ "method": method, "path": path, "body": body }] }),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{id} {answer}");
        }
        let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.assistant_confirmations")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(stored, 0);
    }

    async fn own_connection(pool: &PgPool) -> Uuid {
        sqlx::query_scalar("SELECT id FROM auth.assistant_connections")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    const ASSISTANT_FORBIDDEN: &str =
        "Você não tem permissão para esta operação. Peça acesso ao administrador da empresa.";

    async fn register_items(api: &Running, access: &str, items: Value) -> (StatusCode, Value) {
        mcp_send(
            &api.router,
            "POST",
            "/assistant/confirmations",
            access,
            None,
            &json!({ "tool": "preview_write", "items": items }),
        )
        .await
    }

    #[sqlx::test]
    async fn a_hand_built_confirmation_is_refused_for_each_decision_7_rule_at_register_and_at_write(
        pool: PgPool,
    ) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;
        let own = own_connection(&api.pool).await;
        let other = Uuid::now_v7();
        let cases = [
            (
                "DELETE",
                format!("/assistant-connections/{other}"),
                Value::Null,
                "O assistente só pode encerrar a própria conexão. Para encerrar outras, faça pelo sistema.",
            ),
            (
                "PUT",
                "/company/assistant".to_string(),
                json!({ "enabled": true }),
                "O assistente não pode ativar o assistente da empresa.",
            ),
            (
                "POST",
                "/members".to_string(),
                json!({ "contact": "ana@example.com", "role": "owner" }),
                ASSISTANT_FORBIDDEN,
            ),
            (
                "PATCH",
                format!("/members/{other}"),
                json!({ "permissions": ["member:create"] }),
                ASSISTANT_FORBIDDEN,
            ),
            (
                "POST",
                "/integration-keys".to_string(),
                json!({ "name": "k", "permissions": ["member:read"] }),
                ASSISTANT_FORBIDDEN,
            ),
        ];

        for (method, path, body, message) in &cases {
            let (status, answer) = register_items(
                &api,
                &access,
                json!([
                    { "method": "POST", "path": "/partners", "body": new_partner("Ana", "529.982.247-25") },
                    { "method": method, "path": path, "body": body }
                ]),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {answer}");
            assert_eq!(answer["error"]["message"], *message, "{method} {path}");

            let (status, answer) =
                send_with_another_item_s_confirmation(&api, &access, method, path, body.clone())
                    .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {answer}");
            assert_eq!(answer["error"]["message"], *message, "{method} {path}");
        }
        let stored: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_confirmations WHERE tool = 'preview_write'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(stored, 0);
        assert_eq!(confirmation_items_started(&api.pool).await, 0);
        let (enabled, connections): (bool, i64) = sqlx::query_as(
            "SELECT (SELECT assistant_enabled FROM party.companies),
                    (SELECT count(*) FROM auth.assistant_connections WHERE revoked_at IS NULL)",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert!(enabled);
        assert_eq!(connections, 1);

        for (method, path, body) in [
            (
                "DELETE",
                format!("/assistant-connections/{own}"),
                Value::Null,
            ),
            (
                "PUT",
                "/company/assistant".to_string(),
                json!({ "enabled": false }),
            ),
        ] {
            let (status, answer) = register_items(
                &api,
                &access,
                json!([{ "method": method, "path": path, "body": body }]),
            )
            .await;
            assert_eq!(status, StatusCode::CREATED, "{method} {path} {answer}");
        }
    }

    #[sqlx::test]
    async fn a_note_is_issued_or_sent_again_by_the_assistant_only_with_its_preview_s_hash(
        pool: PgPool,
    ) {
        let Connected { api, access, .. } = connect_assistant_on(pool, "full", with_fiscal()).await;
        let sale = Uuid::now_v7();
        let rejected = Uuid::now_v7();
        let message = "Gere a prévia da nota antes de emitir.";
        let hash = "0123456789abcdef".repeat(4);

        for (path, body) in [
            ("/invoices/issue".to_string(), json!({ "sale_id": sale })),
            (
                "/invoices/issue".to_string(),
                json!({ "sale_id": sale, "document_sha256": "ABC" }),
            ),
            (format!("/invoices/{rejected}/retry"), json!({})),
            (format!("/invoices/{rejected}/retry"), Value::Null),
        ] {
            let (status, answer) = register_items(
                &api,
                &access,
                json!([{ "method": "POST", "path": path, "body": body }]),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {answer}");
            assert_eq!(answer["error"]["message"], message, "{path}");

            let (status, answer) =
                send_with_another_item_s_confirmation(&api, &access, "POST", &path, body.clone())
                    .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {answer}");
            assert_eq!(answer["error"]["message"], message, "{path}");
        }
        assert_eq!(confirmation_items_started(&api.pool).await, 0);

        for (path, body) in [
            (
                "/invoices/issue".to_string(),
                json!({ "sale_id": sale, "document_sha256": hash }),
            ),
            (
                format!("/invoices/{rejected}/retry"),
                json!({ "document_sha256": hash }),
            ),
            (
                format!("/invoices/{rejected}/cancel"),
                json!({ "reason": "Venda desfeita a pedido do comprador" }),
            ),
        ] {
            let (status, answer) = register_items(
                &api,
                &access,
                json!([{ "method": "POST", "path": path, "body": body, "summary": ["Emitir nota fiscal"] }]),
            )
            .await;
            assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
        }
        for summary in [Value::Null, json!([])] {
            let mut item = json!({
                "method": "POST",
                "path": "/invoices/issue",
                "body": { "sale_id": sale, "document_sha256": hash },
            });
            if !summary.is_null() {
                item["summary"] = summary.clone();
            }
            let (status, answer) = register_items(&api, &access, json!([item])).await;
            assert_eq!(
                status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{summary} {answer}"
            );
            assert_eq!(answer["error"]["field"], "summary");
        }
    }

    #[sqlx::test]
    async fn the_note_s_previews_are_full_reads_and_the_screens_issue_without_a_hash(pool: PgPool) {
        let Connected {
            api,
            access,
            session,
            company,
        } = connect_assistant_on(pool, "full", with_fiscal()).await;
        let sale = Uuid::now_v7();
        let note = Uuid::now_v7();

        let (status, answer) = mcp_send(
            &api.router,
            "POST",
            "/invoices/issue/preview",
            &access,
            None,
            &json!({ "sale_id": sale }),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], "fiscal_profile_incomplete");
        let (status, answer) = mcp_send(
            &api.router,
            "POST",
            &format!("/invoices/{note}/retry/preview"),
            &access,
            None,
            &json!({}),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");

        let (status, _, answer) = api
            .call(
                "POST",
                "/invoices/issue",
                Some(&session),
                Some(&company),
                Some(json!({ "sale_id": sale })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], "fiscal_profile_incomplete");
        assert_eq!(confirmation_items_started(&api.pool).await, 0);
    }

    async fn fiscal_profile(api: &Running, session: &str, company: &str, environment: &str) {
        let (status, _, body) = api
            .call(
                "PATCH",
                "/fiscal-profile",
                Some(session),
                Some(company),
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
        sqlx::query("UPDATE fiscal.profiles SET environment = $1")
            .bind(environment)
            .execute(&api.pool)
            .await
            .unwrap();
    }

    fn previewed_issue(sale: Uuid) -> Value {
        json!({
            "method": "POST",
            "path": "/invoices/issue",
            "body": { "sale_id": sale, "document_sha256": "0123456789abcdef".repeat(4) },
            "summary": ["Empresa: Cerealista Boa Safra", "Emitir nota fiscal da venda para João"],
        })
    }

    struct Registered {
        token: String,
        batch: String,
        id: Option<String>,
        answer: Value,
    }

    async fn register_one(api: &Running, access: &str, item: Value) -> Registered {
        let (status, answer) = register_items(api, access, json!([item])).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        let data = &answer["data"];
        Registered {
            token: data["confirmation"].as_str().unwrap().to_string(),
            batch: data["batch_sha256"].as_str().unwrap().to_string(),
            id: data["approval"]["url"]
                .as_str()
                .and_then(|url| url.split_once("?c="))
                .map(|(_, id)| id.to_string()),
            answer: answer.clone(),
        }
    }

    async fn apply_issue(
        api: &Running,
        access: &str,
        registered: &Registered,
        sale: Uuid,
    ) -> (StatusCode, Value) {
        let header = format!("{}; item=0; batch={}", registered.token, registered.batch);
        mcp_send(
            &api.router,
            "POST",
            "/invoices/issue",
            access,
            Some(&header),
            &previewed_issue(sale)["body"],
        )
        .await
    }

    #[sqlx::test]
    async fn a_production_note_waits_for_the_member_s_approval_on_the_screen(pool: PgPool) {
        let Connected {
            api,
            access,
            session,
            company,
        } = connect_assistant_on(pool, "full", with_fiscal()).await;
        fiscal_profile(&api, &session, &company, "production").await;
        let sale = Uuid::now_v7();

        let registered = register_one(&api, &access, previewed_issue(sale)).await;
        let id = registered
            .id
            .clone()
            .expect("production needs the approval");
        assert_eq!(registered.answer["data"]["approval"]["required"], true);
        assert_eq!(
            registered.answer["data"]["approval"]["url"],
            format!("https://app.example.com/assistente/aprovar?c={id}")
        );

        let (status, answer) = apply_issue(&api, &access, &registered, sale).await;
        assert_eq!(status, StatusCode::CONFLICT, "{answer}");
        assert_eq!(answer["error"]["code"], "confirmation_awaiting_approval");
        assert_eq!(
            answer["error"]["url"],
            format!("https://app.example.com/assistente/aprovar?c={id}")
        );
        assert_eq!(
            answer["error"]["message"],
            format!(
                "Aprove esta confirmação na tela do sistema antes de continuar: https://app.example.com/assistente/aprovar?c={id}"
            )
        );
        assert_eq!(confirmation_items_started(&api.pool).await, 0);

        let path = format!("/assistant/confirmations/{id}");
        let (status, _, shown) = api
            .call("GET", &path, Some(&session), Some(&company), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{shown}");
        assert_eq!(shown["data"]["state"], "awaiting");
        assert_eq!(shown["data"]["company_name"], "Cerealista Boa Safra");
        assert_eq!(shown["data"]["client_name"], "Claude");
        assert_eq!(
            shown["data"]["summary"],
            json!([[
                "Empresa: Cerealista Boa Safra",
                "Emitir nota fiscal da venda para João"
            ]])
        );

        let (status, answer) = mcp_send(
            &api.router,
            "POST",
            &format!("{path}/approve"),
            &access,
            None,
            &Value::Null,
        )
        .await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "the assistant never approves {answer}"
        );
        let csrf = api
            .router
            .clone()
            .oneshot(
                Request::post(format!("{path}/approve"))
                    .header("cookie", format!("session={session}"))
                    .header("x-company-id", &company)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(csrf.status(), StatusCode::FORBIDDEN);

        let (status, _, approved) = api
            .call(
                "POST",
                &format!("{path}/approve"),
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{approved}");
        assert_eq!(approved["data"]["state"], "approved");
        let (status, _, again) = api
            .call(
                "POST",
                &format!("{path}/refuse"),
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT, "{again}");
        assert_eq!(again["error"]["code"], "confirmation_not_awaiting");

        let (first, ran) = apply_issue(&api, &access, &registered, sale).await;
        assert_eq!(first, StatusCode::UNPROCESSABLE_ENTITY, "{ran}");
        assert_eq!(ran["error"]["code"], "fiscal_profile_incomplete");
        let (second, again) = apply_issue(&api, &access, &registered, sale).await;
        assert_eq!(second, StatusCode::UNPROCESSABLE_ENTITY, "{again}");
        assert_eq!(again["error"]["code"], "fiscal_profile_incomplete");
        assert_eq!(confirmation_items_started(&api.pool).await, 1);

        let summaries: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events
             WHERE event_type = 'ActionPerformed'
               AND payload::text LIKE '%assistant.confirmation.approve%'
               AND payload::text NOT LIKE '%Emitir nota fiscal%'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(summaries, 1);
    }

    #[sqlx::test]
    async fn a_refused_production_note_is_never_sent(pool: PgPool) {
        let Connected {
            api,
            access,
            session,
            company,
        } = connect_assistant_on(pool, "full", with_fiscal()).await;
        fiscal_profile(&api, &session, &company, "production").await;
        let sale = Uuid::now_v7();
        let registered = register_one(&api, &access, previewed_issue(sale)).await;
        let path = format!(
            "/assistant/confirmations/{}",
            registered.id.clone().unwrap()
        );

        let (status, _, refused) = api
            .call(
                "POST",
                &format!("{path}/refuse"),
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{refused}");
        assert_eq!(refused["data"]["state"], "refused");

        let (status, answer) = apply_issue(&api, &access, &registered, sale).await;
        assert_eq!(status, StatusCode::CONFLICT, "{answer}");
        assert_eq!(answer["error"]["code"], "confirmation_refused");
        assert_eq!(
            answer["error"]["message"],
            "Você recusou esta confirmação na tela do sistema. Nada foi enviado."
        );
        assert_eq!(confirmation_items_started(&api.pool).await, 0);
        let (_, _, shown) = api
            .call("GET", &path, Some(&session), Some(&company), None)
            .await;
        assert_eq!(shown["data"]["state"], "refused");
    }

    #[sqlx::test]
    async fn the_approval_is_only_the_member_s_from_any_active_company_and_before_it_expires(
        pool: PgPool,
    ) {
        let Connected {
            api,
            access,
            session,
            company,
        } = connect_assistant_on(pool, "full", with_fiscal()).await;
        let registered = register_one(&api, &access, previewed_issue(Uuid::now_v7())).await;
        let id = registered
            .id
            .clone()
            .expect("no profile needs the approval");
        let path = format!("/assistant/confirmations/{id}");
        let (status, _, second) = api
            .call(
                "POST",
                "/companies",
                Some(&session),
                None,
                Some(json!({ "name": "Armazém Norte", "document": "45.723.174/0001-10", "kind": "grain_merchant" })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{second}");
        let second = second["data"]["id"].as_str().unwrap().to_string();
        let key = integration_key(&api, &session, &company, &["invoice:create"]).await;

        for active in [Some(second.as_str()), None] {
            let (status, _, shown) = api.call("GET", &path, Some(&session), active, None).await;
            assert_eq!(status, StatusCode::OK, "{active:?} {shown}");
            assert_eq!(shown["data"]["company_name"], "Cerealista Boa Safra");
        }
        for (method, route) in [("GET", path.clone()), ("POST", format!("{path}/approve"))] {
            let (status, _, answer) = api
                .call(method, &route, Some(&key), Some(&company), None)
                .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{route} {answer}");
        }
        let (status, answer) =
            mcp_send(&api.router, "GET", &path, &access, None, &Value::Null).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        let (status, _, unknown) = api
            .call(
                "GET",
                &format!("/assistant/confirmations/{}", Uuid::now_v7()),
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{unknown}");

        sqlx::query("UPDATE party.members SET deleted_at = now() WHERE company_id = $1::uuid")
            .bind(&company)
            .execute(&api.pool)
            .await
            .unwrap();
        for (method, route) in [("GET", path.clone()), ("POST", format!("{path}/approve"))] {
            let (status, _, gone) = api
                .call(method, &route, Some(&session), Some(&second), None)
                .await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{route} {gone}");
        }
        sqlx::query("UPDATE party.members SET deleted_at = NULL WHERE company_id = $1::uuid")
            .bind(&company)
            .execute(&api.pool)
            .await
            .unwrap();

        sqlx::query(
            "UPDATE auth.assistant_confirmations SET expires_at = now() - interval '1 second'",
        )
        .execute(&api.pool)
        .await
        .unwrap();
        let (status, _, expired) = api
            .call(
                "POST",
                &format!("{path}/approve"),
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT, "{expired}");
        assert_eq!(expired["error"]["code"], "confirmation_not_awaiting");
        let (_, _, shown) = api
            .call("GET", &path, Some(&session), Some(&company), None)
            .await;
        assert_eq!(shown["data"]["state"], "expired");
    }

    #[sqlx::test]
    async fn a_homologation_note_needs_no_approval_and_a_changed_summary_is_refused(pool: PgPool) {
        let Connected {
            api,
            access,
            session,
            company,
        } = connect_assistant_on(pool, "full", with_fiscal()).await;
        fiscal_profile(&api, &session, &company, "homologation").await;
        let sale = Uuid::now_v7();

        let registered = register_one(&api, &access, previewed_issue(sale)).await;
        assert_eq!(registered.answer["data"]["approval"], Value::Null);
        let item_hash = registered.answer["data"]["items"][0]["item_sha256"].clone();
        let without_summary = Registered {
            batch: {
                use sha2::{Digest, Sha256};
                let canonical = format!("[{}]", item_hash);
                Sha256::digest(canonical.as_bytes())
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect()
            },
            token: registered.token.clone(),
            id: None,
            answer: Value::Null,
        };
        assert_ne!(without_summary.batch, registered.batch);

        let (status, answer) = apply_issue(&api, &access, &without_summary, sale).await;
        assert_eq!(status, StatusCode::CONFLICT, "{answer}");
        assert_eq!(answer["error"]["code"], "confirmation_changed");
        let (status, answer) = apply_issue(&api, &access, &registered, sale).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], "fiscal_profile_incomplete");
    }

    #[sqlx::test]
    async fn the_assistant_never_switches_the_fiscal_environment_to_production(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_on(pool, "full", with_fiscal()).await;
        let message = "O ambiente de produção só pode ser ativado na tela Perfil fiscal, pelo próprio usuário.";
        let item = |environment: &str| json!({ "method": "POST", "path": "/fiscal-profile/environment", "body": { "environment": environment } });

        let (status, answer) = register_items(&api, &access, json!([item("production")])).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(answer["error"]["message"], message);
        let (status, answer) = send_with_another_item_s_confirmation(
            &api,
            &access,
            "POST",
            "/fiscal-profile/environment",
            json!({ "environment": "production" }),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(answer["error"]["message"], message);

        let (status, answer) = register_items(&api, &access, json!([item("homologation")])).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        assert_eq!(answer["data"]["approval"], Value::Null);
    }

    #[sqlx::test]
    async fn a_read_connection_never_previews_a_note(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_on(pool, "read", with_fiscal()).await;

        let (status, answer) = mcp_send(
            &api.router,
            "POST",
            "/invoices/issue/preview",
            &access,
            None,
            &json!({ "sale_id": Uuid::now_v7() }),
        )
        .await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    }

    #[sqlx::test]
    async fn the_assistant_ends_its_own_connection_through_a_confirmation(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;
        let own = own_connection(&api.pool).await;
        let path = format!("/assistant-connections/{own}");

        let (token, batch) = preview(&api.router, &access, &[("DELETE", &path, Value::Null)]).await;
        let (status, answer) = mcp_send(
            &api.router,
            "DELETE",
            &path,
            &access,
            Some(&format!("{token}; item=0; batch={batch}")),
            &Value::Null,
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{answer}");
        let revoked: bool =
            sqlx::query_scalar("SELECT revoked_at IS NOT NULL FROM auth.assistant_connections")
                .fetch_one(&api.pool)
                .await
                .unwrap();
        assert!(revoked);
    }

    #[sqlx::test]
    async fn a_body_is_refused_on_an_operation_that_takes_none_and_an_empty_one_is_null(
        pool: PgPool,
    ) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;
        let own = own_connection(&api.pool).await;
        let path = format!("/assistant-connections/{own}");

        let (status, answer) = register_items(
            &api,
            &access,
            json!([{ "method": "DELETE", "path": path, "body": { "reason": "x" } }]),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["field"], "body");

        let (token, batch) = preview(&api.router, &access, &[("DELETE", &path, Value::Null)]).await;
        let header = format!("{token}; item=0; batch={batch}");
        let with_body = api
            .router
            .clone()
            .oneshot(
                Request::delete(&path)
                    .header("authorization", format!("Bearer {access}"))
                    .header("x-mcp-secret", MCP_SECRET)
                    .header("assistant-confirmation", &header)
                    .header("content-type", "application/json")
                    .body(Body::from("{\"reason\":\"x\"}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(with_body.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let empty = api
            .router
            .clone()
            .oneshot(
                Request::delete(&path)
                    .header("authorization", format!("Bearer {access}"))
                    .header("x-mcp-secret", MCP_SECRET)
                    .header("assistant-confirmation", &header)
                    .body(Body::from("  \n"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(empty.status(), StatusCode::OK);
    }

    #[sqlx::test]
    async fn a_full_connection_gets_exactly_the_member_s_permissions_and_owner_flag(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "full").await;

        let (status, keys) =
            mcp_get(&api.router, "/integration-keys", &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::OK, "{keys}");
        let (status, records) =
            mcp_get(&api.router, "/change-records", &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::OK, "{records}");

        let member: Uuid =
            sqlx::query_scalar("UPDATE party.members SET role = 'restricted' RETURNING id")
                .fetch_one(&api.pool)
                .await
                .unwrap();
        sqlx::query("INSERT INTO party.member_permissions (member_id, permission) VALUES ($1, 'partner:read')")
            .bind(member)
            .execute(&api.pool)
            .await
            .unwrap();
        let (status, _, screen) = api
            .call("GET", "/titles", Some(&session), Some(&company), None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{screen}");

        let (status, partners) = mcp_get(&api.router, "/partners", &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::OK, "{partners}");
        for path in ["/titles", "/integration-keys", "/change-records"] {
            let (status, answer) = mcp_get(&api.router, path, &access, Some(MCP_SECRET)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {answer}");
        }
    }

    #[sqlx::test]
    async fn a_read_or_partners_titles_connection_reaches_no_full_operation(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "partners_titles").await;
        let own = own_connection(&api.pool).await;

        for path in [
            "/integration-keys",
            "/change-records",
            "/members",
            "/employees",
            "/employees/salary-preview?kind=registered",
            "/employees/00000000-0000-7000-8000-000000000001/salary-launches",
        ] {
            let (status, answer) = mcp_get(&api.router, path, &access, Some(MCP_SECRET)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {answer}");
        }
        let (status, answer) = register_items(
            &api,
            &access,
            json!([{ "method": "DELETE", "path": format!("/assistant-connections/{own}"), "body": null }]),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    }

    mod scheduled_salary {
        use chrono::{Datelike, Days, Months, NaiveDate, Utc};
        use chrono_tz::America::Sao_Paulo;
        use shared_kernel::calendar::{BusinessWeek, national_holidays, nth_business_day};

        use super::*;

        fn first_of_month() -> NaiveDate {
            Utc::now()
                .with_timezone(&Sao_Paulo)
                .date_naive()
                .with_day(1)
                .unwrap()
        }

        /// The fifth business day (Monday to Saturday, no national holiday) of `month`.
        fn fifth_business_day(month: NaiveDate) -> NaiveDate {
            nth_business_day(
                month.year(),
                month.month(),
                5,
                BusinessWeek::MondayToSaturday,
                &national_holidays(month.year()).unwrap(),
            )
            .unwrap()
        }

        fn year_month(month: NaiveDate) -> String {
            month.format("%Y-%m").to_string()
        }

        struct Hired {
            token: String,
            company: String,
            employee_id: String,
            category_id: String,
        }

        async fn category(api: &Running, token: &str, company: &str) -> String {
            let (status, _, body) = api
                .call(
                    "POST",
                    "/categories",
                    Some(token),
                    Some(company),
                    Some(json!({ "name": "Salários CLT", "kind": "expense" })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
            body["data"]["id"].as_str().unwrap().to_string()
        }

        async fn hire(api: &Running, kind: &str, extra: Value) -> Hired {
            let token = api.sign_up_and_log_in().await;
            let company = api.company_of(&token).await;
            let category_id = category(api, &token, &company).await;
            let (status, _, worker) = api
                .call(
                    "POST",
                    "/partners",
                    Some(&token),
                    Some(&company),
                    Some(json!({
                        "name": "Funcionário da Boa Safra",
                        "phone": "(14) 98888-6666",
                        "document": "123.456.789-09",
                        "types": ["employee"]
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{worker}");
            let mut body = json!({
                "partner_id": worker["data"]["id"],
                "kind": kind,
                "job_title": "Operador de secador",
                "admitted_on": "2020-01-06",
                "salary": 300_000,
                "salary_category_id": category_id,
                "previous_month_paid": false
            });
            body.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let (status, _, employee) = api
                .call(
                    "POST",
                    "/employees",
                    Some(&token),
                    Some(&company),
                    Some(body),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{employee}");
            Hired {
                employee_id: employee["data"]["id"].as_str().unwrap().to_string(),
                token,
                company,
                category_id,
            }
        }

        /// The events chain (request, answer, cancellation, answer): deliver until quiet.
        async fn settle(api: &Running) {
            for _ in 0..4 {
                api.dispatcher.deliver_pending().await;
            }
        }

        async fn payments(api: &Running, hired: &Hired) -> Vec<Value> {
            let (status, _, body) = api
                .call(
                    "GET",
                    "/employee-payments?origin=scheduled_salary&per_page=100",
                    Some(&hired.token),
                    Some(&hired.company),
                    None,
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let mut items = body["data"].as_array().unwrap().clone();
            items.sort_by_key(|item| item["due_on"].as_str().unwrap().to_string());
            items
        }

        #[sqlx::test]
        async fn registering_a_registrado_with_a_salary_creates_two_payables_in_finance(
            pool: PgPool,
        ) {
            let api = Running::start(pool).await;
            let hired = hire(&api, "registered", json!({})).await;
            settle(&api).await;

            let items = payments(&api, &hired).await;

            // U-2: the salary due in a month is the previous month's (due 07/11/2026 = October).
            let this_month = first_of_month();
            let next_month = this_month + Months::new(1);
            assert_eq!(items.len(), 2, "{items:?}");
            for (item, due_month) in items.iter().zip([this_month, next_month]) {
                assert_eq!(item["origin"], "scheduled_salary", "{item}");
                assert_eq!(item["kind"], "salary", "{item}");
                assert_eq!(item["status"], "registered", "{item}");
                assert_eq!(item["amount"], 300_000, "{item}");
                assert_eq!(
                    item["due_on"],
                    fifth_business_day(due_month).to_string(),
                    "{item}"
                );
                assert_eq!(
                    item["reference_month"],
                    year_month(due_month - Months::new(1)),
                    "{item}"
                );
                assert_eq!(item["category_id"], hired.category_id.as_str());
                assert!(item["title_id"].is_string(), "{item}");
                assert_eq!(item["title_status"], "open", "{item}");
            }

            let (status, _, launches) = api
                .call(
                    "GET",
                    &format!("/employees/{}/salary-launches", hired.employee_id),
                    Some(&hired.token),
                    Some(&hired.company),
                    None,
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{launches}");
            let launches = launches["data"].as_array().unwrap();
            assert_eq!(launches.len(), 2, "{launches:?}");
            assert!(
                launches.iter().all(
                    |launch| launch["status"] == "launched" && launch["title_status"] == "open"
                ),
                "{launches:?}"
            );
        }

        /// A `Registrado` that existed before the salary feature: no terms, no launches.
        async fn hire_without_terms(api: &Running) -> (Hired, String) {
            let hired = hire(api, "registered", json!({})).await;
            for statement in [
                "DELETE FROM staff.salary_launches",
                "DELETE FROM staff.employee_salaries",
                "DELETE FROM outbox.events WHERE event_type LIKE '%Salary%'",
            ] {
                sqlx::query(statement).execute(&api.pool).await.unwrap();
            }
            let (status, _, employee) = api
                .call(
                    "GET",
                    &format!("/employees/{}", hired.employee_id),
                    Some(&hired.token),
                    Some(&hired.company),
                    None,
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{employee}");
            let partner = employee["data"]["partner_id"].as_str().unwrap().to_string();
            (hired, partner)
        }

        async fn set_salary(api: &Running, hired: &Hired) {
            let (status, _, body) = api
                .call(
                    "PATCH",
                    &format!("/employees/{}", hired.employee_id),
                    Some(&hired.token),
                    Some(&hired.company),
                    Some(json!({ "salary": 300_000, "salary_category_id": hired.category_id, "previous_month_paid": false })),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            settle(api).await;
        }

        #[sqlx::test]
        async fn an_october_salary_paid_by_hand_is_not_launched_again_when_the_salary_is_set(
            pool: PgPool,
        ) {
            let api = Running::start(pool).await;
            let (hired, partner) = hire_without_terms(&api).await;
            let this_month = first_of_month();
            let (status, _, paid) = api
                .call(
                    "POST",
                    "/employee-payments",
                    Some(&hired.token),
                    Some(&hired.company),
                    Some(json!({
                        "employee_id": partner,
                        "kind": "salary",
                        "reference_month": year_month(this_month - Months::new(1)),
                        "amount": 300_000,
                        "due_on": fifth_business_day(this_month).to_string(),
                        "category_id": hired.category_id
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{paid}");

            set_salary(&api, &hired).await;

            let items = payments(&api, &hired).await;
            let next_month = this_month + Months::new(1);
            assert_eq!(items.len(), 2, "{items:?}");
            assert_eq!(
                items[0]["due_on"],
                fifth_business_day(next_month).to_string(),
                "{items:?}"
            );
            assert_eq!(items[0]["reference_month"], year_month(this_month));
            assert_eq!(
                items[1]["reference_month"],
                year_month(next_month),
                "{items:?}"
            );
        }

        #[sqlx::test]
        async fn without_a_manual_payment_the_first_due_payable_is_launched_when_the_salary_is_set(
            pool: PgPool,
        ) {
            let api = Running::start(pool).await;
            let (hired, _) = hire_without_terms(&api).await;

            set_salary(&api, &hired).await;

            let items = payments(&api, &hired).await;
            let this_month = first_of_month();
            assert_eq!(items.len(), 2, "{items:?}");
            assert_eq!(
                items[0]["due_on"],
                fifth_business_day(this_month).to_string(),
                "{items:?}"
            );
            assert_eq!(
                items[0]["reference_month"],
                year_month(this_month - Months::new(1))
            );
        }

        #[sqlx::test]
        async fn a_pj_salary_falls_on_the_chosen_day_of_the_month(pool: PgPool) {
            let api = Running::start(pool).await;
            let hired = hire(&api, "contractor", json!({ "pay_day": 10 })).await;
            settle(&api).await;

            let items = payments(&api, &hired).await;

            assert_eq!(items.len(), 2, "{items:?}");
            let this_month = first_of_month();
            assert_eq!(
                items[0]["due_on"],
                this_month.with_day(10).unwrap().to_string()
            );
            assert_eq!(
                items[0]["reference_month"],
                year_month(this_month - Months::new(1))
            );
        }

        #[sqlx::test]
        async fn terminating_cancels_the_later_unpaid_payable_and_keeps_the_earlier(pool: PgPool) {
            let api = Running::start(pool).await;
            let hired = hire(&api, "registered", json!({})).await;
            settle(&api).await;
            let before_last_day = first_of_month().checked_sub_days(Days::new(1)).unwrap();

            let (status, _, terminated) = api
                .call(
                    "POST",
                    &format!("/employees/{}/terminate", hired.employee_id),
                    Some(&hired.token),
                    Some(&hired.company),
                    Some(json!({ "terminated_on": before_last_day })),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{terminated}");
            assert_eq!(
                terminated["data"]["canceled_months"]
                    .as_array()
                    .unwrap()
                    .len(),
                1,
                "{terminated}"
            );
            settle(&api).await;

            let items = payments(&api, &hired).await;
            assert_eq!(items.len(), 2, "{items:?}");
            assert_eq!(items[0]["status"], "registered", "{items:?}");
            assert_eq!(items[1]["status"], "canceled", "{items:?}");
            assert!(items[1]["title_id"].is_null(), "{items:?}");
        }

        #[sqlx::test]
        async fn removing_cancels_every_unpaid_payable_and_then_the_purge_succeeds(pool: PgPool) {
            let api = Running::start(pool).await;
            let hired = hire(&api, "registered", json!({})).await;
            settle(&api).await;
            let uri = format!("/employees/{}", hired.employee_id);

            let (status, _, refused) = api
                .call(
                    "POST",
                    &format!("{uri}/purge"),
                    Some(&hired.token),
                    Some(&hired.company),
                    None,
                )
                .await;
            let (removed, _, body) = api
                .call(
                    "DELETE",
                    &uri,
                    Some(&hired.token),
                    Some(&hired.company),
                    None,
                )
                .await;
            settle(&api).await;
            let items = payments(&api, &hired).await;
            let (purged, _, purge_body) = api
                .call(
                    "POST",
                    &format!("{uri}/purge"),
                    Some(&hired.token),
                    Some(&hired.company),
                    None,
                )
                .await;

            assert!(status.is_client_error(), "{refused}");
            assert_eq!(removed, StatusCode::OK, "{body}");
            assert_eq!(body["data"]["canceled_months"].as_array().unwrap().len(), 2);
            assert_eq!(items.len(), 2, "{items:?}");
            assert!(
                items.iter().all(|item| item["status"] == "canceled"),
                "{items:?}"
            );
            assert_eq!(purged, StatusCode::OK, "{purge_body}");
        }

        #[sqlx::test]
        async fn the_daily_job_is_idempotent_and_adds_nothing_when_the_months_exist(pool: PgPool) {
            let api = Running::start(pool.clone()).await;
            let hired = hire(&api, "registered", json!({})).await;
            settle(&api).await;

            let directory = || std::sync::Arc::new(FinanceSalaryDirectory::new(pool.clone()));
            let companies = || std::sync::Arc::new(PartyCompanyDirectory::new(pool.clone()));
            let first = staff::launch_salaries(pool.clone(), directory(), companies(), None)
                .await
                .unwrap();
            settle(&api).await;
            let second = staff::launch_salaries(pool.clone(), directory(), companies(), None)
                .await
                .unwrap();
            settle(&api).await;

            assert_eq!(first.launched, 0, "{first:?}");
            assert_eq!(second.launched, 0, "{second:?}");
            assert_eq!(first.failed, 0);
            assert_eq!(payments(&api, &hired).await.len(), 2);
        }
    }

    async fn salaried_employee(
        api: &Running,
        session: &str,
        company: &str,
        document: &str,
        salary: Option<i64>,
    ) -> String {
        let (status, _, partner) = api
            .call(
                "POST",
                "/partners",
                Some(session),
                Some(company),
                Some(json!({
                    "name": "Funcionário do Assistente",
                    "phone": "(14) 98888-6666",
                    "document": document,
                    "types": ["employee"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{partner}");
        let mut body = json!({
            "partner_id": partner["data"]["id"],
            "kind": if salary.is_some() { "registered" } else { "day_laborer" },
            "job_title": "Operador",
            "admitted_on": "2020-01-06"
        });
        if let Some(salary) = salary {
            let (status, _, category) = api
                .call(
                    "POST",
                    "/categories",
                    Some(session),
                    Some(company),
                    Some(json!({ "name": format!("Salários {document}"), "kind": "expense" })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{category}");
            body["salary"] = json!(salary);
            body["salary_category_id"] = category["data"]["id"].clone();
            body["previous_month_paid"] = json!(false);
        }
        let (status, _, employee) = api
            .call(
                "POST",
                "/employees",
                Some(session),
                Some(company),
                Some(body),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{employee}");
        employee["data"]["id"].as_str().unwrap().to_string()
    }

    const EMPLOYEE_DATA: &str = "Dados de funcionários, ponto e folha de pagamento ficam fora do assistente: ele não lê nem altera. Use as telas do sistema.";

    /// AC-8c: a full connection gets no preview for any employee or time-clock write, salary or
    /// not, and stores nothing.
    #[sqlx::test]
    async fn the_full_assistant_gets_no_preview_for_any_employee_or_time_clock_write(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "full").await;
        let with_salary =
            salaried_employee(&api, &session, &company, "123.456.789-09", Some(300_000)).await;
        let plain = salaried_employee(&api, &session, &company, "529.982.247-25", None).await;

        for item in [
            json!({ "method": "POST", "path": "/employees", "body": {
                "partner_id": Uuid::now_v7(), "kind": "registered", "job_title": "x",
                "admitted_on": "2026-01-05", "salary": 300_000 } }),
            json!({ "method": "POST", "path": "/employees", "body": {
                "partner_id": Uuid::now_v7(), "kind": "day_laborer", "job_title": "x",
                "admitted_on": "2026-01-05" } }),
            json!({ "method": "PATCH", "path": format!("/employees/{plain}"), "body": { "job_title": "Chefe" } }),
            json!({ "method": "PATCH", "path": format!("/employees/{with_salary}"), "body": { "pay_day": 10 } }),
            json!({ "method": "POST", "path": format!("/employees/{plain}/terminate"), "body": {} }),
            json!({ "method": "DELETE", "path": format!("/employees/{plain}"), "body": null }),
        ] {
            let (status, answer) = register_items(&api, &access, json!([item.clone()])).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{item} {answer}");
            assert_eq!(answer["error"]["message"], EMPLOYEE_DATA, "{item}");
        }
        assert_eq!(confirmations_stored(&api.pool).await, 0);
        let (_, _, stored) = api
            .call(
                "GET",
                &format!("/employees/{plain}"),
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(stored["data"]["job_title"], "Operador", "{stored}");
        assert_ne!(stored["data"]["status"], "terminated", "{stored}");
    }

    /// AC-8c: a full connection reads no employee, punch, sheet or employee payment, and a
    /// write sent with a confirmation header is refused before it runs.
    #[sqlx::test]
    async fn the_full_assistant_never_reads_or_writes_employees_or_the_time_clock(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "full").await;
        let employee = salaried_employee(&api, &session, &company, "529.982.247-25", None).await;
        for path in [
            "/employees".to_string(),
            format!("/employees/{employee}"),
            "/time-punches".to_string(),
            "/employee-payments".to_string(),
        ] {
            let (status, answer) = mcp_get(&api.router, &path, &access, Some(MCP_SECRET)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {answer}");
            assert_eq!(answer["error"]["message"], EMPLOYEE_DATA, "{path}");
        }
        let update = format!("/employees/{employee}");
        let header = format!("{}; item=0; batch={}", Uuid::now_v7(), "0".repeat(64));
        let (status, answer) = mcp_send(
            &api.router,
            "PATCH",
            &update,
            &access,
            Some(&header),
            &json!({ "job_title": "Chefe" }),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(answer["error"]["message"], EMPLOYEE_DATA);
        let (_, _, stored) = api
            .call("GET", &update, Some(&session), Some(&company), None)
            .await;
        assert_eq!(stored["data"]["job_title"], "Operador", "{stored}");
    }

    /// AC-3 (user, 2026-12-12): one 403 `forbidden`, two texts: the employees' data one, and
    /// for any other denial the one that tells the member whom to ask.
    #[sqlx::test]
    async fn the_assistant_s_denials_say_why_employees_apart_from_the_others(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "read").await;
        for (path, message) in [
            ("/employees", EMPLOYEE_DATA),
            ("/payroll/runs", EMPLOYEE_DATA),
            ("/members", ASSISTANT_FORBIDDEN),
            ("/integration-keys", ASSISTANT_FORBIDDEN),
        ] {
            let (status, answer) = mcp_get(&api.router, path, &access, Some(MCP_SECRET)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {answer}");
            assert_eq!(answer["error"]["code"], "forbidden", "{path}");
            assert_eq!(answer["error"]["message"], message, "{path}");
        }
        let (status, answer) = register_items(
            &api,
            &access,
            json!([{ "method": "POST", "path": "/partners", "body": new_partner("Ana", "529.982.247-25") }]),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(answer["error"]["message"], ASSISTANT_FORBIDDEN);
    }

    async fn an_employee_write_is_refused_in_scope(pool: PgPool, scope: &str) {
        let Connected { api, access, .. } = connect_assistant_with(pool, scope).await;
        for body in [json!({ "salary": 1 }), json!({ "job_title": "Operador" })] {
            let (status, _) = register_items(
                &api,
                &access,
                json!([{ "method": "POST", "path": "/employees", "body": body }]),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{scope} {body}");
        }
    }

    #[sqlx::test]
    async fn the_read_scope_still_reaches_no_employee_write(pool: PgPool) {
        an_employee_write_is_refused_in_scope(pool, "read").await;
    }

    #[sqlx::test]
    async fn the_partners_titles_scope_still_reaches_no_employee_write(pool: PgPool) {
        an_employee_write_is_refused_in_scope(pool, "partners_titles").await;
    }

    #[sqlx::test]
    async fn the_full_scope_reaches_no_employee_write_either(pool: PgPool) {
        an_employee_write_is_refused_in_scope(pool, "full").await;
    }

    async fn confirmations_stored(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM auth.assistant_confirmations")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn make_restricted(pool: &PgPool, permissions: &[&str]) {
        let member: Uuid =
            sqlx::query_scalar("UPDATE party.members SET role = 'restricted' RETURNING id")
                .fetch_one(pool)
                .await
                .unwrap();
        for permission in permissions {
            sqlx::query(
                "INSERT INTO party.member_permissions (member_id, permission) VALUES ($1, $2)",
            )
            .bind(member)
            .bind(permission)
            .execute(pool)
            .await
            .unwrap();
        }
    }

    async fn send_raw(
        router: &Router,
        method: &str,
        path: &str,
        access: &str,
        body: impl Into<Body>,
    ) -> StatusCode {
        router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .header("authorization", format!("Bearer {access}"))
                    .header("x-mcp-secret", MCP_SECRET)
                    .header("content-type", "application/json")
                    .body(body.into())
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    }

    #[sqlx::test]
    async fn a_full_member_gets_no_confirmation_for_a_write_they_lack(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;
        make_restricted(&api.pool, &["partner:read", "partner:create"]).await;
        let partner = new_partner("Ana Produtora", "529.982.247-25");

        for items in [
            json!([{ "method": "PATCH", "path": "/partners/0190a8a8-7b1c-7c3e-8f00-000000000001", "body": { "name": "Bia" } }]),
            json!([{ "method": "POST", "path": "/titles", "body": {} }]),
            json!([{ "method": "PUT", "path": "/company/assistant", "body": { "enabled": false } }]),
            json!([
                { "method": "POST", "path": "/partners", "body": partner },
                { "method": "POST", "path": "/fields", "body": {} }
            ]),
        ] {
            let (status, answer) = register_items(&api, &access, items.clone()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{items} {answer}");
        }
        assert_eq!(confirmations_stored(&api.pool).await, 0);

        let (status, answer) = register_items(
            &api,
            &access,
            json!([{ "method": "POST", "path": "/partners", "body": partner }]),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
    }

    #[sqlx::test]
    async fn a_full_non_owner_cannot_grant_through_the_assistant_what_they_lack(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;
        make_restricted(
            &api.pool,
            &[
                "member:create",
                "member:update",
                "partner:read",
                "partner:create",
            ],
        )
        .await;

        for (method, path) in [
            ("POST", "/members".to_string()),
            (
                "PATCH",
                "/members/0190a8a8-7b1c-7c3e-8f00-000000000001".to_string(),
            ),
        ] {
            let body = json!({ "contact": "ana@example.com", "role": "restricted", "permissions": ["title:create"] });
            let (status, answer) = register_items(
                &api,
                &access,
                json!([{ "method": method, "path": path, "body": body }]),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {answer}");
            let (status, answer) =
                send_with_another_item_s_confirmation(&api, &access, method, &path, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {answer}");
        }
        assert_eq!(confirmations_stored(&api.pool).await, 2);
        let members: i64 = sqlx::query_scalar("SELECT count(*) FROM party.members")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(members, 1);
    }

    #[sqlx::test]
    async fn a_malformed_or_oversized_registration_is_refused_and_registers_nothing(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;
        let partner = new_partner("Ana Produtora", "529.982.247-25");

        for body in [
            Body::from("{ not json"),
            Body::from(
                json!({ "tool": "preview_write", "items": [{ "method": "POST" }] }).to_string(),
            ),
            Body::from(
                json!({ "tool": "preview_write", "items": [{ "path": "/partners" }] }).to_string(),
            ),
            Body::from(
                json!({ "tool": "preview_write", "items": [{ "method": 1, "path": "/partners" }] })
                    .to_string(),
            ),
            Body::from(json!({ "tool": "preview_write" }).to_string()),
            Body::empty(),
        ] {
            let status = send_raw(
                &api.router,
                "POST",
                "/assistant/confirmations",
                &access,
                body,
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN);
        }
        let items: Vec<Value> = (0..101)
            .map(|_| json!({ "method": "POST", "path": "/partners", "body": partner }))
            .collect();
        let (status, answer) = register_items(&api, &access, Value::Array(items)).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{answer}");
        assert_eq!(answer["error"]["code"], "too_many_requests");
        assert_eq!(confirmations_stored(&api.pool).await, 0);
    }

    #[sqlx::test]
    async fn a_write_body_that_is_not_json_is_400_and_one_over_1_mib_is_413(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;

        let status = send_raw(&api.router, "POST", "/partners", &access, "{ not json").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let large = format!("{{\"name\":\"{}\"}}", "a".repeat(1024 * 1024));
        let status = send_raw(&api.router, "POST", "/partners", &access, large).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(partners_named(&api.pool, "Ana Produtora").await, 0);
    }

    #[sqlx::test]
    async fn a_percent_encoded_path_parameter_is_refused_at_register_and_on_the_route(
        pool: PgPool,
    ) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "full").await;
        let (status, _, partner) = api
            .call(
                "POST",
                "/partners",
                Some(&session),
                Some(&company),
                Some(new_partner("Ana Produtora", "529.982.247-25")),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{partner}");
        let encoded = partner["data"]["id"].as_str().unwrap().replace('-', "%2D");
        let path = format!("/partners/{encoded}");
        let body = json!({ "name": "Bia Produtora" });

        let (status, answer) = register_items(
            &api,
            &access,
            json!([{ "method": "PATCH", "path": path, "body": body }]),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(confirmations_stored(&api.pool).await, 0);
        let (status, answer) =
            send_with_another_item_s_confirmation(&api, &access, "PATCH", &path, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(partners_named(&api.pool, "Ana Produtora").await, 1);
    }

    #[sqlx::test]
    async fn a_head_on_a_write_only_route_is_closed_to_the_assistant(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;

        for path in ["/company/purge/cancel", "/titles", "/partners"] {
            let status = send_raw(&api.router, "HEAD", path, &access, Body::empty()).await;
            let expected = if path == "/company/purge/cancel" {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::OK
            };
            assert_eq!(status, expected, "{path}");
        }
    }

    #[sqlx::test]
    async fn the_assistant_connects_reads_through_the_mcp_and_stops_after_the_revocation(
        pool: PgPool,
    ) {
        let Connected {
            api,
            company,
            access,
            ..
        } = connect_assistant(pool).await;

        let (status, active) = send_form(
            &api.router,
            "/oauth/introspect",
            Some(&format!("Bearer {MCP_SECRET}")),
            &[("token", &access)],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(active["active"], true);
        assert_eq!(active["aud"], MCP_URL);
        assert_eq!(active["company_id"], company.as_str());

        let (status, partners) = mcp_get(&api.router, "/partners", &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::OK, "{partners}");
        assert!(partners["data"].is_array());

        let (status, _) = send_form(
            &api.router,
            "/oauth/revoke",
            None,
            &[("token", &access), ("client_id", CLIENT_ID)],
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, body) = mcp_get(&api.router, "/partners", &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    }

    #[sqlx::test]
    async fn the_assistant_reads_only_its_connection_s_company_and_each_read_is_recorded_via_the_assistant(
        pool: PgPool,
    ) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant(pool).await;
        let (status, _, other) = api
            .call(
                "POST",
                "/companies",
                Some(&session),
                None,
                Some(json!({
                    "name": "Cerealista Outra Safra",
                    "document": "11.444.777/0001-61",
                    "kind": "grain_merchant"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{other}");
        let other = other["data"]["id"].as_str().unwrap().to_string();
        let (status, _, partner) = api
            .call(
                "POST",
                "/partners",
                Some(&session),
                Some(&other),
                Some(json!({
                    "name": "João da Silva",
                    "phone": "(14) 98888-7777",
                    "document": "529.982.247-25",
                    "types": ["producer"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{partner}");

        let response = api
            .router
            .clone()
            .oneshot(
                Request::get("/partners")
                    .header("authorization", format!("Bearer {access}"))
                    .header("x-mcp-secret", MCP_SECRET)
                    .header("x-company-id", &other)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let refused: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            refused,
            json!({ "error": { "code": "not_found", "message": "Registro não encontrado." } })
        );
        let (status, partners) = mcp_get(&api.router, "/partners", &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::OK, "{partners}");
        assert_eq!(partners["data"], json!([]), "{partners}");

        api.dispatcher.deliver_pending().await;
        let request_id: Uuid = headers["x-request-id"].to_str().unwrap().parse().unwrap();
        let (recorded_company, connection): (Option<Uuid>, Option<Uuid>) = sqlx::query_as(
            "SELECT company_id, assistant_connection_id FROM audit.request_records
             WHERE request_id = $1",
        )
        .bind(request_id)
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(recorded_company, None);
        assert!(connection.is_some());
        let read_in_its_company: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit.request_records
             WHERE company_id = $1 AND assistant_connection_id IS NOT NULL",
        )
        .bind(company.parse::<Uuid>().unwrap())
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(read_in_its_company, 1);
    }

    #[sqlx::test]
    async fn the_assistant_reads_a_task_s_history_without_the_name_of_a_file(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant(pool).await;
        let send = |path: &'static str, body: Value| {
            api.call("POST", path, Some(&session), Some(&company), Some(body))
        };
        let (status, _, area) = send("/areas", json!({ "name": "Barracão" })).await;
        assert_eq!(status, StatusCode::CREATED, "{area}");
        let (_, _, me) = api.call("GET", "/me", Some(&session), None, None).await;
        let (status, _, task) = send(
            "/tasks",
            json!({
                "title": "Trocar a correia",
                "area_id": area["data"]["id"],
                "responsible_ids": [me["data"]["id"]]
            }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{task}");
        let task = task["data"]["id"].as_str().unwrap();
        sqlx::query(
            "INSERT INTO tasks.task_files
               (id, company_id, task_id, kind, content_type, size_bytes, sha256, original_name,
                uploaded_by, uploaded_at)
             SELECT gen_random_uuid(), company_id, id, 'pdf', 'application/pdf', 10,
                    repeat('a', 64), 'orcamento.pdf', gen_random_uuid(), now()
             FROM tasks.tasks WHERE id = $1",
        )
        .bind(task.parse::<Uuid>().unwrap())
        .execute(&api.pool)
        .await
        .unwrap();
        let path = format!("/tasks/{task}/timeline");

        let (seen, _, by_person) = api
            .call("GET", &path, Some(&session), Some(&company), None)
            .await;
        let (read, by_assistant) = mcp_get(&api.router, &path, &access, Some(MCP_SECRET)).await;

        assert_eq!(
            (seen, read),
            (StatusCode::OK, StatusCode::OK),
            "{by_assistant}"
        );
        assert_eq!(
            by_person["data"][0]["file"],
            json!({ "kind": "pdf", "name": "orcamento.pdf" })
        );
        assert_eq!(
            by_assistant["data"][0]["file"],
            json!({ "kind": "pdf", "name": null })
        );
        assert!(!by_assistant.to_string().contains("orcamento"));
    }

    #[sqlx::test]
    async fn the_mcp_lists_the_connection_s_companies_without_naming_one_and_nobody_else_does(
        pool: PgPool,
    ) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "partners_titles").await;

        let (status, listed) = mcp_get(
            &api.router,
            "/assistant/companies",
            &access,
            Some(MCP_SECRET),
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{listed}");
        assert_eq!(listed["data"].as_array().unwrap().len(), 1, "{listed}");
        assert_eq!(listed["data"][0]["id"], json!(company));
        assert_eq!(listed["data"][0]["scope"], json!("partners_titles"));
        assert_eq!(listed["data"][0]["owner"], json!(true));
        assert!(listed["data"][0]["name"].is_string());
        assert!(listed["data"][0]["kind"].is_string());
        let response = api
            .router
            .clone()
            .oneshot(
                Request::get("/assistant/companies")
                    .header("authorization", format!("Bearer {access}"))
                    .header("x-mcp-secret", MCP_SECRET)
                    .header("x-company-id", "not-a-uuid")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let (status, _, _) = api
            .call(
                "GET",
                "/assistant/companies",
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = mcp_get(&api.router, "/assistant/companies", &access, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        for _ in 0..57 {
            let (status, _) = mcp_get(
                &api.router,
                "/assistant/companies",
                &access,
                Some(MCP_SECRET),
            )
            .await;
            assert_eq!(status, StatusCode::OK);
        }
        let (status, _) = mcp_get(&api.router, "/partners", &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::OK);

        sqlx::query("UPDATE party.companies SET assistant_enabled = false")
            .execute(&api.pool)
            .await
            .unwrap();
        let (status, listed) = mcp_get(
            &api.router,
            "/assistant/companies",
            &access,
            Some(MCP_SECRET),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(listed["data"], json!([]));
        let (status, refused) = mcp_get(
            &api.router,
            "/assistant/companies",
            &access,
            Some(MCP_SECRET),
        )
        .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused["error"]["code"], json!("too_many_requests"));
    }

    struct TwoCompanies {
        api: Running,
        session: String,
        a: String,
        b: String,
        access: String,
    }

    async fn new_company(api: &Running, session: &str, name: &str, document: &str) -> String {
        let (status, _, created) = api
            .call(
                "POST",
                "/companies",
                Some(session),
                None,
                Some(json!({ "name": name, "document": document, "kind": "grain_merchant" })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        created["data"]["id"].as_str().unwrap().to_string()
    }

    async fn enable_assistant(api: &Running, session: &str, company: &str) {
        let (status, _, body) = api
            .call(
                "PUT",
                "/company/assistant",
                Some(session),
                Some(company),
                Some(json!({ "enabled": true })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn connect_two_companies(pool: PgPool, scope_a: &str, scope_b: &str) -> TwoCompanies {
        let api = Running::start_with(pool, assistant_config(MCP_URL)).await;
        let session = api.sign_up_and_log_in().await;
        let a = api.company_of(&session).await;
        let b = new_company(&api, &session, "Cerealista Segunda", "11.444.777/0001-61").await;
        enable_assistant(&api, &session, &a).await;
        enable_assistant(&api, &session, &b).await;

        let query = serde_urlencoded::to_string([
            ("response_type", "code"),
            ("client_id", CLIENT_ID),
            ("redirect_uri", REDIRECT_URI),
            ("state", "xyz"),
            ("code_challenge", CHALLENGE),
            ("code_challenge_method", "S256"),
            ("scope", "read full"),
            ("resource", MCP_URL),
        ])
        .unwrap();
        let response = api
            .router
            .clone()
            .oneshot(
                Request::get(format!("/oauth/authorize?{query}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        let request = response.headers()["location"]
            .to_str()
            .unwrap()
            .strip_prefix("https://app.example.com/conectar-assistente?request=")
            .unwrap()
            .to_string();
        let (status, _, allowed) = api
            .call(
                "POST",
                &format!("/auth/assistant/authorizations/{request}/consent"),
                Some(&session),
                None,
                Some(json!({ "companies": [
                    { "company_id": a, "scope": scope_a },
                    { "company_id": b, "scope": scope_b },
                ] })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{allowed}");
        let redirect_to = allowed["data"]["redirect_to"].as_str().unwrap();
        let pairs: Vec<(String, String)> =
            serde_urlencoded::from_str(redirect_to.split_once('?').unwrap().1).unwrap();
        let code = pairs
            .iter()
            .find(|(name, _)| name == "code")
            .unwrap()
            .1
            .clone();
        let (status, issued) = send_form(
            &api.router,
            "/oauth/token",
            None,
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", REDIRECT_URI),
                ("client_id", CLIENT_ID),
                ("code_verifier", VERIFIER),
                ("resource", MCP_URL),
            ],
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{issued}");
        let access = issued["access_token"].as_str().unwrap().to_string();
        TwoCompanies {
            api,
            session,
            a,
            b,
            access,
        }
    }

    async fn mcp_in(
        router: &Router,
        method: &str,
        path: &str,
        access: &str,
        companies: &[&str],
        confirmation: Option<&str>,
        body: Option<&Value>,
    ) -> (StatusCode, Value, Option<Uuid>) {
        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", format!("Bearer {access}"))
            .header("x-mcp-secret", MCP_SECRET);
        for company in companies {
            builder = builder.header("x-company-id", *company);
        }
        if let Some(confirmation) = confirmation {
            builder = builder.header("assistant-confirmation", confirmation);
        }
        let body = match body {
            Some(body) => {
                builder = builder.header("content-type", "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let response = router
            .clone()
            .oneshot(builder.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let request_id = response
            .headers()
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok());
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            request_id,
        )
    }

    async fn preview_in(
        router: &Router,
        access: &str,
        company: &str,
        method: &str,
        path: &str,
        body: &Value,
    ) -> (StatusCode, Value) {
        let (status, issued, _) = mcp_in(
            router,
            "POST",
            "/assistant/confirmations",
            access,
            &[company],
            None,
            Some(&json!({
                "tool": "party_preview_partners",
                "items": [{ "method": method, "path": path, "body": body }]
            })),
        )
        .await;
        (status, issued)
    }

    async fn recorded_company_of(api: &Running, request_id: Uuid) -> Option<Uuid> {
        api.dispatcher.deliver_pending().await;
        sqlx::query_scalar("SELECT company_id FROM audit.request_records WHERE request_id = $1")
            .bind(request_id)
            .fetch_one(&api.pool)
            .await
            .unwrap()
    }

    fn unknown_record() -> Value {
        json!({ "error": { "code": "not_found", "message": "Registro não encontrado." } })
    }

    #[sqlx::test]
    async fn a_two_company_connection_reads_both_and_writes_only_where_it_was_consented_full(
        pool: PgPool,
    ) {
        let TwoCompanies {
            api,
            session,
            a,
            b,
            access,
        } = connect_two_companies(pool, "full", "read").await;
        let router = &api.router;
        let ana = new_partner("Ana Produtora", "529.982.247-25");

        for company in [&a, &b] {
            let (status, body, request_id) =
                mcp_in(router, "GET", "/partners", &access, &[company], None, None).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            assert_eq!(
                recorded_company_of(&api, request_id.unwrap()).await,
                Some(company.parse().unwrap())
            );
        }

        let (status, issued) = preview_in(router, &access, &a, "POST", "/partners", &ana).await;
        assert_eq!(status, StatusCode::CREATED, "{issued}");
        let header = format!(
            "{}; item=0; batch={}",
            issued["data"]["confirmation"].as_str().unwrap(),
            issued["data"]["batch_sha256"].as_str().unwrap()
        );
        let (status, body, _) = mcp_in(
            router,
            "POST",
            "/partners",
            &access,
            &[&a],
            Some(&header),
            Some(&ana),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");

        let (status, refused) = preview_in(router, &access, &b, "POST", "/partners", &ana).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
        let (status, refused, _) = mcp_in(
            router,
            "POST",
            "/partners",
            &access,
            &[&b],
            None,
            Some(&ana),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
        assert_eq!(partners_named(&api.pool, "Ana Produtora").await, 1);

        for (method, path, body) in [
            ("GET", "/partners", None),
            ("POST", "/partners", Some(&ana)),
            (
                "POST",
                "/assistant/confirmations",
                Some(&json!({ "tool": "party_preview_partners", "items": [] })),
            ),
        ] {
            let (status, refused, request_id) =
                mcp_in(router, method, path, &access, &[], None, body).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{method} {path}");
            assert_eq!(
                refused,
                json!({ "error": { "code": "assistant_company_required", "message": "Informe a empresa desta solicitação." } })
            );
            assert_eq!(recorded_company_of(&api, request_id.unwrap()).await, None);
        }

        let comma = format!("{a},{b}");
        for headers in [
            vec![a.as_str(), a.as_str()],
            vec![comma.as_str()],
            vec!["42"],
        ] {
            let (status, refused, _) =
                mcp_in(router, "GET", "/partners", &access, &headers, None, None).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{headers:?}");
            assert_eq!(refused["error"]["code"], json!("bad_request"));
        }

        let c = new_company(&api, &session, "Cerealista Terceira", "04.597.362/0001-62").await;
        enable_assistant(&api, &session, &c).await;
        for company in [c.clone(), Uuid::now_v7().to_string()] {
            let (status, refused, request_id) =
                mcp_in(router, "GET", "/partners", &access, &[&company], None, None).await;
            assert_eq!(status, StatusCode::NOT_FOUND);
            assert_eq!(refused, unknown_record());
            assert_eq!(recorded_company_of(&api, request_id.unwrap()).await, None);
        }
        let (status, unknown, _) = mcp_in(
            router,
            "GET",
            &format!("/partners/{}", Uuid::now_v7()),
            &access,
            &[&a],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(unknown, unknown_record());

        let connection: Uuid = sqlx::query_scalar("SELECT id FROM auth.assistant_connections")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        let row: Uuid = sqlx::query_scalar(
            "SELECT id FROM auth.assistant_connection_companies WHERE company_id = $1",
        )
        .bind(b.parse::<Uuid>().unwrap())
        .fetch_one(&api.pool)
        .await
        .unwrap();
        for connection in [connection, Uuid::now_v7()] {
            let (status, _, _) = mcp_in(
                router,
                "DELETE",
                &format!("/assistant-connections/{connection}/companies/{row}"),
                &access,
                &[&a],
                None,
                None,
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN);
        }
        let active: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.assistant_connection_companies WHERE removed_at IS NULL",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(active, 2);
    }

    #[sqlx::test]
    async fn refusals_without_a_company_spend_the_member_s_own_budget_and_no_company_s(
        pool: PgPool,
    ) {
        let TwoCompanies { api, a, access, .. } = connect_two_companies(pool, "full", "read").await;

        let mut statuses = Vec::new();
        for _ in 0..61 {
            let (status, _, _) =
                mcp_in(&api.router, "GET", "/partners", &access, &["x"], None, None).await;
            statuses.push(status);
        }

        assert!(
            statuses[..60]
                .iter()
                .all(|status| *status == StatusCode::BAD_REQUEST)
        );
        assert_eq!(statuses[60], StatusCode::TOO_MANY_REQUESTS);
        let (status, _, _) =
            mcp_in(&api.router, "GET", "/partners", &access, &[&a], None, None).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[sqlx::test]
    async fn a_confirmation_registered_in_one_company_is_never_claimed_in_another(pool: PgPool) {
        let TwoCompanies {
            api, a, b, access, ..
        } = connect_two_companies(pool, "full", "full").await;
        let ana = new_partner("Ana Produtora", "529.982.247-25");
        let (status, issued) =
            preview_in(&api.router, &access, &a, "POST", "/partners", &ana).await;
        assert_eq!(status, StatusCode::CREATED, "{issued}");
        let header = format!(
            "{}; item=0; batch={}",
            issued["data"]["confirmation"].as_str().unwrap(),
            issued["data"]["batch_sha256"].as_str().unwrap()
        );

        let (status, refused, _) = mcp_in(
            &api.router,
            "POST",
            "/partners",
            &access,
            &[&b],
            Some(&header),
            Some(&ana),
        )
        .await;

        assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
        assert_eq!(refused, unknown_confirmation());
        assert_eq!(partners_named(&api.pool, "Ana Produtora").await, 0);
        assert_eq!(confirmation_items_started(&api.pool).await, 0);

        let (status, refused, _) = mcp_in(
            &api.router,
            "POST",
            "/partners",
            &access,
            &[],
            Some(&header),
            Some(&ana),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
        assert_eq!(
            refused["error"]["code"],
            json!("assistant_company_required")
        );
        assert_eq!(confirmation_items_started(&api.pool).await, 0);

        let (status, created, _) = mcp_in(
            &api.router,
            "POST",
            "/partners",
            &access,
            &[&a],
            Some(&header),
            Some(&ana),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        assert_eq!(partners_named(&api.pool, "Ana Produtora").await, 1);
    }

    #[sqlx::test]
    async fn the_owner_flag_follows_each_company_of_the_connection(pool: PgPool) {
        let TwoCompanies {
            api, a, b, access, ..
        } = connect_two_companies(pool, "full", "full").await;
        sqlx::query("UPDATE party.members SET role = 'restricted' WHERE company_id = $1")
            .bind(b.parse::<Uuid>().unwrap())
            .execute(&api.pool)
            .await
            .unwrap();

        let (status, listed, _) = mcp_in(
            &api.router,
            "GET",
            "/assistant-connections?view=company",
            &access,
            &[&a],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        let (status, refused, _) = mcp_in(
            &api.router,
            "GET",
            "/assistant-connections?view=company",
            &access,
            &[&b],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    }

    #[sqlx::test]
    async fn a_company_that_disables_the_assistant_leaves_the_connection_with_the_neutral_answer(
        pool: PgPool,
    ) {
        let TwoCompanies {
            api, a, b, access, ..
        } = connect_two_companies(pool, "full", "read").await;
        sqlx::query("UPDATE party.companies SET assistant_enabled = false WHERE id = $1")
            .bind(b.parse::<Uuid>().unwrap())
            .execute(&api.pool)
            .await
            .unwrap();

        let (status, refused, request_id) =
            mcp_in(&api.router, "GET", "/partners", &access, &[&b], None, None).await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(refused, unknown_record());
        assert_eq!(recorded_company_of(&api, request_id.unwrap()).await, None);
        let reason: Option<String> = sqlx::query_scalar(
            "SELECT removed_reason FROM auth.assistant_connection_companies WHERE company_id = $1",
        )
        .bind(b.parse::<Uuid>().unwrap())
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(reason.as_deref(), Some("company_disabled"));
        let (status, _, _) =
            mcp_in(&api.router, "GET", "/partners", &access, &[&a], None, None).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[sqlx::test]
    async fn a_company_that_leaves_ends_only_its_access_and_the_last_one_ends_the_connection(
        pool: PgPool,
    ) {
        let TwoCompanies {
            api, a, b, access, ..
        } = connect_two_companies(pool, "full", "full").await;
        let router = &api.router;
        let user_id: Uuid = sqlx::query_scalar("SELECT user_id FROM auth.assistant_connections")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE party.members SET deleted_at = now() WHERE company_id = $1 AND user_id = $2",
        )
        .bind(b.parse::<Uuid>().unwrap())
        .bind(user_id)
        .execute(&api.pool)
        .await
        .unwrap();

        let (status, refused, request_id) =
            mcp_in(router, "GET", "/partners", &access, &[&b], None, None).await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(refused, unknown_record());
        assert_eq!(recorded_company_of(&api, request_id.unwrap()).await, None);
        let reason: Option<String> = sqlx::query_scalar(
            "SELECT removed_reason FROM auth.assistant_connection_companies WHERE company_id = $1",
        )
        .bind(b.parse::<Uuid>().unwrap())
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(reason.as_deref(), Some("membership_lost"));
        let (status, refused, _) =
            mcp_in(router, "GET", "/partners", &access, &[&b], None, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(refused, unknown_record());
        let (status, _, _) = mcp_in(router, "GET", "/partners", &access, &[&a], None, None).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, _) = mcp_in(router, "GET", "/partners", &access, &[], None, None).await;
        assert_eq!(status, StatusCode::OK);
        let (status, refused, _) = mcp_in(
            router,
            "POST",
            "/assistant/confirmations",
            &access,
            &[],
            None,
            Some(&json!({ "tool": "party_preview_partners", "items": [] })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
        assert_eq!(
            refused["error"]["code"],
            json!("assistant_company_required")
        );

        sqlx::query("UPDATE party.companies SET assistant_enabled = false WHERE id = $1")
            .bind(a.parse::<Uuid>().unwrap())
            .execute(&api.pool)
            .await
            .unwrap();
        let (status, _, _) = mcp_in(router, "GET", "/partners", &access, &[&a], None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let revoked: Option<String> =
            sqlx::query_scalar("SELECT revoked_reason FROM auth.assistant_connections")
                .fetch_one(&api.pool)
                .await
                .unwrap();
        assert_eq!(revoked.as_deref(), Some("no_company"));
        let (status, _, _) = mcp_in(router, "GET", "/partners", &access, &[&a], None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    async fn payroll_expense_in_march(api: &Running, session: &str, company: &str) {
        let (status, _, account) = api
            .call(
                "POST",
                "/accounts",
                Some(session),
                Some(company),
                Some(json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{account}");
        let (status, _, categories) = api
            .call(
                "GET",
                "/categories?per_page=100",
                Some(session),
                Some(company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{categories}");
        let salaries = categories["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|category| category["name"] == "Salários")
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let (status, _, body) = api
            .call(
                "PATCH",
                &format!("/categories/{salaries}"),
                Some(session),
                Some(company),
                Some(json!({ "is_payroll": true })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let (status, _, body) = api
            .call(
                "POST",
                "/transactions",
                Some(session),
                Some(company),
                Some(json!({
                    "account_id": account["data"]["id"], "direction": "out", "amount": 5_000,
                    "occurred_on": "2026-03-05", "description": "Salário", "category_id": salaries
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    /// Security F-5 (user, 2026-12-12): the assistant gets each account's opening and closing
    /// balance of the listed period, payroll included; a screen doesn't. Security L-1 (user,
    /// 2026-12-13): only for whole calendar months already over.
    #[sqlx::test]
    async fn the_assistant_s_transaction_list_carries_the_period_balances_and_a_screen_s_does_not(
        pool: PgPool,
    ) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "read").await;
        payroll_expense_in_march(&api, &session, &company).await;
        let path = "/transactions?from=2026-03-01&to=2026-03-31";

        let (status, answer) = mcp_get(&api.router, path, &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let balances = answer["period_balances"].as_array().unwrap();
        assert_eq!(balances.len(), 1, "{answer}");
        assert_eq!(balances[0]["account_name"], "Caixa");
        assert_eq!(balances[0]["opening"], 0);
        assert_eq!(balances[0]["closing"], -5_000);

        let partial = "/transactions?from=2026-03-06&to=2026-03-31";
        let (status, answer) = mcp_get(&api.router, partial, &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert_eq!(answer["data"], json!([]), "{answer}");
        assert!(answer.get("period_balances").is_none(), "{answer}");

        let (status, _, screen) = api
            .call("GET", path, Some(&session), Some(&company), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{screen}");
        assert!(screen.get("period_balances").is_none(), "{screen}");
    }

    #[sqlx::test]
    async fn the_assistant_is_told_to_hide_a_plantio_s_manual_payroll_entry(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "read").await;
        payroll_expense_in_march(&api, &session, &company).await;
        let planting = Uuid::now_v7();
        sqlx::query("UPDATE finance.transactions SET planting_id = $1")
            .bind(planting)
            .execute(&api.pool)
            .await
            .unwrap();

        let path = format!("/transactions?planting_id={planting}");
        let (status, listed) = mcp_get(&api.router, &path, &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        let (status, employees) = mcp_get(
            &api.router,
            "/assistant/employees",
            &access,
            Some(MCP_SECRET),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{employees}");

        assert_eq!(listed["data"].as_array().unwrap().len(), 1, "{listed}");
        assert_eq!(
            employees["payroll_record_ids"],
            json!([listed["data"][0]["id"]])
        );
    }

    /// QA [Backend] of #111 AC-3: only the assistant's token gets the new generic text; the same
    /// denial for a screen and for an integration key keeps the kernel's.
    #[sqlx::test]
    async fn qa_the_same_denial_keeps_the_generic_text_for_a_screen_and_an_integration_key(
        pool: PgPool,
    ) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "read").await;
        let (status, _, created) = api
            .call(
                "POST",
                "/integration-keys",
                Some(&session),
                Some(&company),
                Some(json!({ "name": "k", "permissions": ["partner:read"] })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let key = format!("Bearer {}", created["key"].as_str().unwrap());
        make_restricted(&api.pool, &["partner:read"]).await;

        for path in ["/transactions", "/employees"] {
            let (status, _, screen) = api
                .call("GET", path, Some(&session), Some(&company), None)
                .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {screen}");
            assert_eq!(screen["error"]["code"], "forbidden", "{path}");
            assert_eq!(
                screen["error"]["message"], "Você não tem permissão para esta ação.",
                "{path} {screen}"
            );
        }
        let (status, _, by_key) = api
            .call("GET", "/transactions", Some(&key), None, None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{by_key}");
        assert_eq!(by_key["error"]["code"], "forbidden");
        assert_eq!(
            by_key["error"]["message"],
            "Você não tem permissão para esta ação."
        );

        let (status, answer) =
            mcp_get(&api.router, "/transactions", &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(answer["error"]["code"], "forbidden");
        assert_eq!(answer["error"]["message"], ASSISTANT_FORBIDDEN);
        let (status, answer) = mcp_get(&api.router, "/employees", &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(answer["error"]["message"], EMPLOYEE_DATA);
    }

    const MARCH_EXPENSES: &str = "/finance/reports/expenses?from=2026-03-01&to=2026-03-31";

    #[sqlx::test]
    async fn an_owner_over_a_read_scope_with_payroll_summary_gets_personnel(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "read").await;
        payroll_expense_in_march(&api, &session, &company).await;
        assert!(
            auth::assistant_scope_permissions()
                .iter()
                .any(|(scope, permissions)| *scope == "read"
                    && permissions.contains(&shared_kernel::value_objects::PAYROLL_SUMMARY_READ)),
            "ADR 0017 Decision 12 puts payroll_summary:read in the read scope (ADR 0020 D1-2 case 2)"
        );

        let (status, report) =
            mcp_get(&api.router, MARCH_EXPENSES, &access, Some(MCP_SECRET)).await;

        assert_eq!(status, StatusCode::OK, "{report}");
        assert_eq!(report["data"]["personnel"]["paid"], 5_000);
        assert_eq!(report["data"]["total"]["paid"], 5_000);

        let (status, _, on_screen) = api
            .call("GET", MARCH_EXPENSES, Some(&session), Some(&company), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{on_screen}");
        assert_eq!(
            on_screen["data"]["personnel"]["paid"], 5_000,
            "the same owner on the screen"
        );
    }

    #[sqlx::test]
    async fn an_owner_over_a_full_scope_gets_personnel(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "full").await;
        payroll_expense_in_march(&api, &session, &company).await;

        let (status, report) =
            mcp_get(&api.router, MARCH_EXPENSES, &access, Some(MCP_SECRET)).await;

        assert_eq!(status, StatusCode::OK, "{report}");
        assert_eq!(report["data"]["personnel"]["paid"], 5_000);
        assert_eq!(report["data"]["total"]["paid"], 5_000);
    }

    #[sqlx::test]
    async fn the_three_reports_tell_the_assistant_when_the_payroll_is_left_out(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "read").await;
        payroll_expense_in_march(&api, &session, &company).await;

        for (report, mark) in [
            ("/finance/reports/expenses", "/data/period/payroll_left_out"),
            ("/finance/reports/categories", "/payroll_left_out"),
            ("/drying/reports/cost", "/data/payroll_left_out"),
        ] {
            for (range, left_out) in [
                ("from=2026-03-05&to=2026-03-05", true),
                ("from=2026-03-01&to=2026-03-31", false),
            ] {
                let path = format!("{report}?{range}");
                let (status, answer) = mcp_get(&api.router, &path, &access, Some(MCP_SECRET)).await;
                assert_eq!(status, StatusCode::OK, "{path}: {answer}");
                assert_eq!(
                    answer.pointer(mark).cloned(),
                    left_out.then_some(json!(true)),
                    "{path}"
                );
                let (status, _, on_screen) = api
                    .call("GET", &path, Some(&session), Some(&company), None)
                    .await;
                assert_eq!(status, StatusCode::OK, "{path}: {on_screen}");
                assert_eq!(on_screen.pointer(mark), None, "{path}");
            }
        }
    }

    #[test]
    fn no_scope_narrowed_from_the_member_carries_the_payroll_permission() {
        for (scope, permissions) in auth::assistant_scope_permissions() {
            if auth::assistant_scope_follows_the_member(scope) {
                continue;
            }
            assert!(
                !permissions.contains(&shared_kernel::value_objects::PAYROLL_READ),
                "{scope}: a member's payroll:read must never survive the intersection (ADR 0020 D1-2 case 3)"
            );
        }
    }

    #[sqlx::test]
    async fn an_assistant_token_needs_the_mcp_secret_and_the_mcp_audience(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant(pool).await;

        for secret in [None, Some("another-secret-of-at-least-32-characters")] {
            let (status, _) = mcp_get(&api.router, "/partners", &access, secret).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{secret:?}");
        }
        let elsewhere = build(
            api.pool.clone(),
            &assistant_config("https://other.example.com/mcp"),
            &gateways(),
            openapi::spec(),
        )
        .unwrap();
        let (status, _) = mcp_get(&elsewhere, "/partners", &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = mcp_get(&api.router, "/partners", &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[sqlx::test]
    async fn an_owner_s_assistant_is_never_owner_reads_only_its_scope_and_writes_nothing(
        pool: PgPool,
    ) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant(pool).await;

        let (status, _, _) = api
            .call(
                "GET",
                "/integration-keys",
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) =
            mcp_get(&api.router, "/integration-keys", &access, Some(MCP_SECRET)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        let response = api
            .router
            .clone()
            .oneshot(
                Request::patch("/me")
                    .header("authorization", format!("Bearer {access}"))
                    .header("x-mcp-secret", MCP_SECRET)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "name": "Outro" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let name: String = sqlx::query_scalar("SELECT name FROM party.users")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(name, "Dora");
    }

    #[sqlx::test]
    async fn losing_the_membership_fails_the_next_call_and_revokes_the_connection(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant(pool).await;
        sqlx::query("UPDATE party.members SET deleted_at = now()")
            .execute(&api.pool)
            .await
            .unwrap();

        let (status, _) = mcp_get(&api.router, "/partners", &access, Some(MCP_SECRET)).await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let revoked: bool =
            sqlx::query_scalar("SELECT revoked_at IS NOT NULL FROM auth.assistant_connections")
                .fetch_one(&api.pool)
                .await
                .unwrap();
        assert!(revoked);
    }

    #[sqlx::test]
    async fn a_disabled_assistant_fails_the_next_call_before_its_event_is_delivered(pool: PgPool) {
        let Connected { api, access, .. } = connect_assistant(pool).await;
        sqlx::query("UPDATE party.companies SET assistant_enabled = false")
            .execute(&api.pool)
            .await
            .unwrap();

        let (status, _) = mcp_get(&api.router, "/partners", &access, Some(MCP_SECRET)).await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test]
    async fn the_mcp_gets_the_company_s_employees_removed_ones_included_and_nobody_else_does(
        pool: PgPool,
    ) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant(pool).await;
        let (status, _, created) = api
            .call(
                "POST",
                "/partners",
                Some(&session),
                Some(&company),
                Some(json!({
                    "name": "José da Silva",
                    "document": "111.444.777-35",
                    "phone": "(14) 96666-6666",
                    "types": ["employee"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let id = created["data"]["id"].as_str().unwrap();
        let (status, _, _) = api
            .call(
                "DELETE",
                &format!("/partners/{id}"),
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        assert!(status.is_success(), "{status}");
        let (status, _, _) = api
            .call(
                "POST",
                "/partners",
                Some(&session),
                Some(&company),
                Some(json!({
                    "name": "José da Silva Filho",
                    "document": "529.982.247-25",
                    "phone": "(14) 95555-5555",
                    "types": ["producer"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);

        let (status, employees) = mcp_get(
            &api.router,
            "/assistant/employees",
            &access,
            Some(MCP_SECRET),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            employees["data"],
            json!([{ "id": id, "name": "José da Silva", "document": "11144477735" }])
        );
        assert_eq!(employees["namesakes"], json!(["José da Silva Filho"]));
        assert_eq!(employees["payroll_record_ids"], json!([]));
        let (status, _, _) = api
            .call(
                "GET",
                "/assistant/employees",
                Some(&session),
                Some(&company),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = mcp_get(&api.router, "/assistant/employees", &access, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test]
    async fn the_assistants_partner_list_counts_and_pages_only_what_it_shows(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant(pool.clone()).await;
        let mut ids = Vec::new();
        for (name, document, types) in [
            ("Ana Lima", "529.982.247-25", json!(["producer"])),
            ("Rui Costa", "390.533.447-05", json!(["producer"])),
            ("Eva Reis", "111.444.777-35", json!(["employee"])),
            ("José Lima", "11.222.333/0001-81", json!(["producer"])),
        ] {
            let (status, _, created) = api
                .call(
                    "POST",
                    "/partners",
                    Some(&session),
                    Some(&company),
                    Some(json!({ "name": name, "document": document,
                        "phone": "(14) 95555-5555", "types": types })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{created}");
            ids.push(created["data"]["id"].as_str().unwrap().to_owned());
        }
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, job_title, admitted_on, terminated_on, version,
                created_at)
             VALUES ($1, $2, $3, 'registered', 'Operador', '2025-01-01', '2025-06-01', 1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company.parse::<Uuid>().unwrap())
        .bind(ids[1].parse::<Uuid>().unwrap())
        .execute(&pool)
        .await
        .unwrap();

        for (query, names, total) in [
            ("", vec!["José Lima", "Ana Lima"], 2),
            ("?per_page=1&page=2", vec!["Ana Lima"], 2),
            ("?search=eva", vec![], 0),
            ("?search=390533", vec![], 0),
            ("?type=employee", vec![], 0),
        ] {
            let path = format!("/partners{query}");
            let (status, body) = mcp_get(&api.router, &path, &access, Some(MCP_SECRET)).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let found: Vec<&str> = body["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|partner| partner["name"].as_str().unwrap())
                .collect();
            assert_eq!(found, names, "{query}");
            assert_eq!(body["meta"]["total"], total, "{query}");
        }
        let (_, _, body) = api
            .call("GET", "/partners", Some(&session), Some(&company), None)
            .await;
        assert_eq!(body["meta"]["total"], 4);
    }

    #[sqlx::test]
    async fn the_mcp_gets_former_employees_whose_employee_type_was_removed(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant(pool.clone()).await;
        let mut ids = Vec::new();
        for (name, document, phone) in [
            ("Ana Lima", "529.982.247-25", "(14) 95555-5555"),
            ("Rui Costa", "390.533.447-05", "(14) 94444-4444"),
        ] {
            let (status, _, created) = api
                .call(
                    "POST",
                    "/partners",
                    Some(&session),
                    Some(&company),
                    Some(json!({
                        "name": name,
                        "document": document,
                        "phone": phone,
                        "types": ["producer"]
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{created}");
            ids.push(
                created["data"]["id"]
                    .as_str()
                    .unwrap()
                    .parse::<Uuid>()
                    .unwrap(),
            );
        }
        let company_id: Uuid = company.parse().unwrap();
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, job_title, admitted_on, terminated_on, version,
                created_at)
             VALUES ($1, $2, $3, 'registered', 'Operador', '2025-01-01', '2025-06-01', 1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(ids[0])
        .execute(&pool)
        .await
        .unwrap();
        let category_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ($1, $2, 'Folha', 'expense', now())",
        )
        .bind(category_id)
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.employee_payments
               (id, company_id, employee_id, kind, reference_month, amount, due_on, category_id,
                status, created_at)
             VALUES ($1, $2, $3, 'salary', '2026-09-01', 100, '2026-10-05', $4, 'registered', now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(ids[1])
        .bind(category_id)
        .execute(&pool)
        .await
        .unwrap();

        let (status, employees) = mcp_get(
            &api.router,
            "/assistant/employees",
            &access,
            Some(MCP_SECRET),
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{employees}");
        let mut found: Vec<&str> = employees["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|employee| employee["name"].as_str().unwrap())
            .collect();
        found.sort();
        assert_eq!(found, ["Ana Lima", "Rui Costa"]);
    }

    #[test]
    fn every_read_permission_is_in_an_assistant_scope_or_never_granted() {
        let granted: Vec<&str> = auth::assistant_scope_permissions()
            .into_iter()
            .flat_map(|(_, permissions)| permissions.iter().copied())
            .collect();
        for permission in permission_catalog(true)
            .iter()
            .filter(|permission| permission.ends_with(":read"))
        {
            assert!(
                granted.contains(permission)
                    || auth::ASSISTANT_NEVER_GRANTED
                        .iter()
                        .any(|never| permission.starts_with(never)),
                "{permission}"
            );
        }
    }

    #[sqlx::test]
    async fn the_api_refuses_an_assistant_token_on_routes_outside_the_module_reads(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant(pool).await;
        for path in [
            "/companies",
            "/auth/sessions",
            "/me/contact-changes",
            "/payment-account-changes/companies",
            "/company-exports",
            "/assistant-connections?view=own",
            "/members",
            "/change-records",
            "/request-records",
            "/integration-keys",
            "/permissions",
            "/fiscal-profile",
            "/employees",
            "/time-punches",
            "/employee-payments",
        ] {
            let (status, body) = mcp_get(&api.router, path, &access, Some(MCP_SECRET)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {body}");
        }
        for path in ["/companies", "/auth/sessions", "/permissions"] {
            let (status, _, _) = api
                .call("GET", path, Some(&session), Some(&company), None)
                .await;
            assert_eq!(status, StatusCode::OK, "{path}");
        }
        for path in ["/me", "/company", "/partners"] {
            let (status, body) = mcp_get(&api.router, path, &access, Some(MCP_SECRET)).await;
            assert_eq!(status, StatusCode::OK, "{path} {body}");
        }
    }

    // ---- QA [Backend] #73 payables without a payee (black-box over HTTP) ----

    async fn qa_category(api: &Running, token: &str, company: &str, name: &str) -> Value {
        let (_, _, categories) = api
            .call(
                "GET",
                "/categories?per_page=100",
                Some(token),
                Some(company),
                None,
            )
            .await;
        categories["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .unwrap()["id"]
            .clone()
    }

    async fn qa_partner(
        api: &Running,
        token: &str,
        company: &str,
        name: &str,
        doc: &str,
    ) -> String {
        let (status, _, p) = api
            .call(
                "POST",
                "/partners",
                Some(token),
                Some(company),
                Some(json!({ "name": name, "phone": "(14) 97777-6666", "document": doc, "types": ["supplier"] })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{p}");
        p["data"]["id"].as_str().unwrap().to_string()
    }

    fn qa_title(kind: &str, category: &Value, partner: Option<Value>, amount: i64) -> Value {
        let mut body = json!({
            "kind": kind, "description": "Conta QA", "category_id": category,
            "installments": [{ "due_on": "2026-04-10", "amount": amount }]
        });
        if let Some(partner) = partner {
            body["partner_id"] = partner;
        }
        body
    }

    #[sqlx::test]
    async fn qa73_manual_payable_without_payee_create_validate_list_filter(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let c = Some(company.as_str());
        let t = Some(token.as_str());
        let energy = qa_category(&api, &token, &company, "Energia").await;
        let income = qa_category(&api, &token, &company, "Outras receitas").await;
        let joao = qa_partner(&api, &token, &company, "Joao QA", "529.982.247-25").await;

        // AC-1: omitted and explicit null
        let (s, _, a) = api
            .call(
                "POST",
                "/titles",
                t,
                c,
                Some(qa_title("payable", &energy, None, 10_000)),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{a}");
        assert!(a["data"]["partner_id"].is_null(), "{a}");
        assert!(a["data"]["partner_name"].is_null(), "{a}");
        assert!(
            a["data"].get("partner_id").is_some(),
            "key must be present as null: {a}"
        );
        let (s, _, b) = api
            .call(
                "POST",
                "/titles",
                t,
                c,
                Some(qa_title("payable", &energy, Some(Value::Null), 10_000)),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{b}");
        assert!(b["data"]["partner_id"].is_null());
        // empty string / garbage
        for bad in [
            json!(""),
            json!("not-a-uuid"),
            json!(Uuid::now_v7().to_string()),
        ] {
            let (s, _, e) = api
                .call(
                    "POST",
                    "/titles",
                    t,
                    c,
                    Some(qa_title("payable", &energy, Some(bad.clone()), 10_000)),
                )
                .await;
            assert!(
                s == StatusCode::UNPROCESSABLE_ENTITY
                    || s == StatusCode::BAD_REQUEST
                    || s == StatusCode::NOT_FOUND,
                "{bad} -> {s} {e}"
            );
        }
        // AC-2: receivable without partner
        for p in [None, Some(Value::Null)] {
            let (s, _, e) = api
                .call(
                    "POST",
                    "/titles",
                    t,
                    c,
                    Some(qa_title("receivable", &income, p, 10_000)),
                )
                .await;
            assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{e}");
            assert_eq!(e["error"]["code"], "invalid", "{e}");
            assert_eq!(e["error"]["field"], "partner_id", "{e}");
        }
        // AC-3: a client cannot force an origin
        let mut forged = qa_title("payable", &energy, None, 10_000);
        forged["origin"] = json!("purchase");
        let (s, _, f) = api.call("POST", "/titles", t, c, Some(forged)).await;
        println!("forged origin -> {s} {f}");
        let manual_count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM finance.titles WHERE origin <> 'manual'")
                .fetch_one(&api.pool)
                .await
                .unwrap();
        assert_eq!(manual_count, 0, "a client created a non-manual title");

        // with-payee title for the filter
        let (s, _, with) = api
            .call(
                "POST",
                "/titles",
                t,
                c,
                Some(qa_title("payable", &energy, Some(json!(joao)), 20_000)),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{with}");
        // AC-5
        let (_, _, all) = api.call("GET", "/titles?per_page=100", t, c, None).await;
        assert_eq!(all["meta"]["total"], 4, "{all}");
        let (_, _, filtered) = api
            .call(
                "GET",
                &format!("/titles?per_page=100&partner_id={joao}"),
                t,
                c,
                None,
            )
            .await;
        assert_eq!(filtered["meta"]["total"], 1, "{filtered}");
        assert_eq!(filtered["data"][0]["id"], with["data"]["id"]);
        // totals in meta include the payee-less in unfiltered
        let (_, _, open) = api
            .call(
                "GET",
                "/titles?kind=payable&status=open&per_page=100",
                t,
                c,
                None,
            )
            .await;
        assert_eq!(open["meta"]["total"], 4);
        assert_eq!(open["meta"]["totals"]["open_amount"], 50_000, "{open}");
        // search by text
        let (s, _, q) = api
            .call("GET", "/titles?search=Conta%20QA&per_page=100", t, c, None)
            .await;
        println!("search -> {s} {}", q["meta"]);
        // GET detail
        let id = a["data"]["id"].as_str().unwrap();
        let (s, _, d) = api.call("GET", &format!("/titles/{id}"), t, c, None).await;
        assert_eq!(s, StatusCode::OK);
        assert!(
            d["data"]["partner_id"].is_null() && d["data"]["partner_name"].is_null(),
            "{d}"
        );
        // list rows
        for row in all["data"].as_array().unwrap() {
            if row["id"] != with["data"]["id"] {
                assert!(
                    row["partner_id"].is_null() && row["partner_name"].is_null(),
                    "{row}"
                );
            }
        }
        // payment-account related field must not break
        let (s, _, d2) = api.call("GET", &format!("/titles/{id}"), t, c, None).await;
        assert_eq!(s, StatusCode::OK);
        println!("detail keys: {}", d2["data"]);
    }

    #[sqlx::test]
    async fn qa73_payee_set_change_clear_and_settlement_rules(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let c = Some(company.as_str());
        let t = Some(token.as_str());
        let energy = qa_category(&api, &token, &company, "Energia").await;
        let income = qa_category(&api, &token, &company, "Outras receitas").await;
        let joao = qa_partner(&api, &token, &company, "Joao QA", "529.982.247-25").await;
        let maria = qa_partner(&api, &token, &company, "Maria QA", "390.533.447-05").await;
        let (s, _, acc) = api
            .call("POST", "/accounts", t, c, Some(json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" })))
            .await;
        assert_eq!(s, StatusCode::CREATED, "{acc}");
        let account = acc["data"]["id"].clone();

        let (_, _, created) = api
            .call(
                "POST",
                "/titles",
                t,
                c,
                Some(qa_title("payable", &energy, None, 10_000)),
            )
            .await;
        let id = created["data"]["id"].as_str().unwrap().to_string();
        let path = format!("/titles/{id}");

        // set
        let (s, _, r) = api
            .call("PATCH", &path, t, c, Some(json!({ "partner_id": joao })))
            .await;
        assert_eq!(s, StatusCode::OK, "{r}");
        assert_eq!(r["data"]["partner_id"], json!(joao));
        assert_eq!(r["data"]["partner_name"], "Joao QA");
        // unrelated edit keeps payee (absent != null)
        let (s, _, r) = api
            .call(
                "PATCH",
                &path,
                t,
                c,
                Some(json!({ "description": "Outra" })),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{r}");
        assert_eq!(
            r["data"]["partner_id"],
            json!(joao),
            "absent partner_id must not clear: {r}"
        );
        // change
        let (s, _, r) = api
            .call("PATCH", &path, t, c, Some(json!({ "partner_id": maria })))
            .await;
        assert_eq!(s, StatusCode::OK, "{r}");
        assert_eq!(r["data"]["partner_id"], json!(maria));
        // unknown partner
        let (s, _, r) = api
            .call(
                "PATCH",
                &path,
                t,
                c,
                Some(json!({ "partner_id": Uuid::now_v7().to_string() })),
            )
            .await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{r}");
        // clear before settlement
        let (s, _, r) = api
            .call("PATCH", &path, t, c, Some(json!({ "partner_id": null })))
            .await;
        assert_eq!(s, StatusCode::OK, "{r}");
        assert!(
            r["data"]["partner_id"].is_null() && r["data"]["partner_name"].is_null(),
            "{r}"
        );
        // clear again (idempotent)
        let (s, _, r) = api
            .call("PATCH", &path, t, c, Some(json!({ "partner_id": null })))
            .await;
        assert_eq!(s, StatusCode::OK, "{r}");
        // clearing with a stale version -> conflict still
        let (s, _, r) = api
            .call(
                "PATCH",
                &path,
                t,
                c,
                Some(json!({ "partner_id": null, "version": 0 })),
            )
            .await;
        assert_eq!(s, StatusCode::CONFLICT, "{r}");

        // settlements on payee-less payable: partial, then remove, then full
        let (_, _, d) = api.call("GET", &path, t, c, None).await;
        let version = d["data"]["version"].clone();
        let (s, _, st) = api
            .call(
                "POST",
                "/settlements",
                t,
                c,
                Some(json!({
                "title_id": id, "version": version, "installment_number": 1,
                "account_id": account, "amount": 4_000, "settled_on": "2026-04-12" })),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{st}");
        let (_, _, d) = api.call("GET", &path, t, c, None).await;
        assert_eq!(d["data"]["status"], "partial", "{d}");
        assert!(d["data"]["partner_id"].is_null());
        // statement (transactions) works with no subject
        let (s, _, tx) = api.call("GET", "/transactions", t, c, None).await;
        assert_eq!(s, StatusCode::OK, "{tx}");
        assert_eq!(tx["meta"]["total"], 1);
        println!("tx row: {}", tx["data"][0]);
        // clear after settlement -> 422 invalid partner_id: first set payee (allowed any time)
        let (s, _, r) = api
            .call("PATCH", &path, t, c, Some(json!({ "partner_id": joao })))
            .await;
        assert_eq!(
            s,
            StatusCode::OK,
            "set after settlement must be allowed: {r}"
        );
        let (s, _, r) = api
            .call("PATCH", &path, t, c, Some(json!({ "partner_id": maria })))
            .await;
        assert_eq!(
            s,
            StatusCode::UNPROCESSABLE_ENTITY,
            "change after settlement: {r}"
        );
        assert_eq!(r["error"]["code"], "invalid", "{r}");
        assert_eq!(r["error"]["field"], "partner_id", "{r}");
        let (s, _, r) = api
            .call("PATCH", &path, t, c, Some(json!({ "partner_id": null })))
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
        assert_eq!(r["error"]["code"], "invalid", "{r}");
        assert_eq!(r["error"]["field"], "partner_id", "{r}");
        let (_, _, d) = api.call("GET", &path, t, c, None).await;
        assert_eq!(d["data"]["partner_id"], json!(joao));
        // remove settlement then clear works again
        let sid = d["data"]["settlements"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let (s, _, r) = api
            .call(
                "DELETE",
                &format!("/settlements/{sid}"),
                t,
                c,
                Some(json!({ "reason": "Lançada em duplicidade." })),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{r}");
        let (s, _, r) = api
            .call("PATCH", &path, t, c, Some(json!({ "partner_id": null })))
            .await;
        assert_eq!(s, StatusCode::OK, "{r}");
        // pay in full w/o payee
        let (_, _, d) = api.call("GET", &path, t, c, None).await;
        let (s, _, st) = api
            .call(
                "POST",
                "/settlements",
                t,
                c,
                Some(json!({
                "title_id": id, "version": d["data"]["version"], "installment_number": 1,
                "account_id": account, "amount": 10_000, "settled_on": "2026-04-12" })),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{st}");
        let (_, _, d) = api.call("GET", &path, t, c, None).await;
        assert_eq!(d["data"]["status"], "settled", "{d}");
        // overpay refused
        let (s, _, st) = api
            .call(
                "POST",
                "/settlements",
                t,
                c,
                Some(json!({
                "title_id": id, "version": d["data"]["version"], "installment_number": 1,
                "account_id": account, "amount": 1, "settled_on": "2026-04-12" })),
            )
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{st}");

        // receivable: partner stays required and cannot be cleared or changed
        let (s, _, rec) = api
            .call(
                "POST",
                "/titles",
                t,
                c,
                Some(qa_title("receivable", &income, Some(json!(joao)), 5_000)),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{rec}");
        let rpath = format!("/titles/{}", rec["data"]["id"].as_str().unwrap());
        let (s, _, r) = api
            .call("PATCH", &rpath, t, c, Some(json!({ "partner_id": null })))
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
        assert_eq!(r["error"]["field"], "partner_id", "{r}");
        let (s, _, r) = api
            .call("PATCH", &rpath, t, c, Some(json!({ "partner_id": maria })))
            .await;
        assert_eq!(
            s,
            StatusCode::UNPROCESSABLE_ENTITY,
            "receivable payee change: {r}"
        );
        // same partner re-sent on a receivable (no-op) - report behaviour
        let (s, _, r) = api
            .call("PATCH", &rpath, t, c, Some(json!({ "partner_id": joao })))
            .await;
        println!("receivable re-send same partner -> {s} {r}");

        // generated payable: flip origin by SQL (a client has no way to create one) and try
        let (_, _, g) = api
            .call(
                "POST",
                "/titles",
                t,
                c,
                Some(qa_title("payable", &energy, Some(json!(joao)), 5_000)),
            )
            .await;
        let gid = g["data"]["id"].as_str().unwrap().to_string();
        let flipped = sqlx::query("UPDATE finance.titles SET origin = 'purchase', origin_id = gen_random_uuid() WHERE id = $1::uuid")
            .bind(&gid).execute(&api.pool).await;
        println!(
            "flip origin -> {:?}",
            flipped.as_ref().map(|r| r.rows_affected())
        );
        if flipped.is_ok() {
            let gpath = format!("/titles/{gid}");
            for body in [
                json!({ "partner_id": null }),
                json!({ "partner_id": maria }),
            ] {
                let (s, _, r) = api.call("PATCH", &gpath, t, c, Some(body.clone())).await;
                assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "generated {body}: {r}");
                assert_eq!(r["error"]["field"], "partner_id", "{r}");
            }
            // DB guard
            let e = sqlx::query("UPDATE finance.titles SET partner_id = NULL WHERE id = $1::uuid")
                .bind(&gid)
                .execute(&api.pool)
                .await;
            assert!(e.is_err(), "DB must refuse partner-less generated payable");
        }
        // DB guard: receivable w/o partner, via SQL
        let e = sqlx::query("UPDATE finance.titles SET partner_id = NULL WHERE id = $1::uuid")
            .bind(rec["data"]["id"].as_str().unwrap())
            .execute(&api.pool)
            .await;
        assert!(e.is_err(), "DB must refuse partner-less receivable");
    }

    #[sqlx::test]
    async fn qa73_audit_export_isolation(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let c = Some(company.as_str());
        let t = Some(token.as_str());
        let energy = qa_category(&api, &token, &company, "Energia").await;
        let joao = qa_partner(&api, &token, &company, "Joao QA", "529.982.247-25").await;
        let (_, _, a) = api
            .call(
                "POST",
                "/titles",
                t,
                c,
                Some(qa_title("payable", &energy, None, 10_000)),
            )
            .await;
        let id = a["data"]["id"].as_str().unwrap().to_string();
        let (s, _, r) = api
            .call(
                "PATCH",
                &format!("/titles/{id}"),
                t,
                c,
                Some(json!({ "partner_id": joao })),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{r}");
        let (s, _, r) = api
            .call(
                "PATCH",
                &format!("/titles/{id}"),
                t,
                c,
                Some(json!({ "partner_id": null })),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{r}");

        // audit
        api.dispatcher.deliver_pending().await;
        let (s, _, recs) = api
            .call(
                "GET",
                &format!("/change-records?entity_id={id}&per_page=100"),
                t,
                c,
                None,
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{recs}");
        println!("change records: {}", recs);
        assert!(recs["meta"]["total"].as_i64().unwrap() >= 3, "{recs}");
        let text = recs.to_string();
        assert!(!text.contains("Sem favorecido"));

        // export titulos.csv through the finance data source
        use data_export::CompanyDataSource;
        let source = crate::adapters::FinanceCompanyData::new(api.pool.clone());
        let company_id: Uuid = company.parse().unwrap();
        let mut csv = String::new();
        let mut page = 1;
        loop {
            let batch = source.files(company_id, page).await.unwrap();
            for entry in &batch.entries {
                println!("export entry: {}", entry.path());
                if entry.path().ends_with("titulos.csv") {
                    csv.push_str(&String::from_utf8_lossy(entry.bytes()));
                }
            }
            if !batch.has_more {
                break;
            }
            page += 1;
        }
        println!("titulos.csv:\n{csv}");
        assert!(csv.contains(&id), "payee-less title missing from export");
        assert!(!csv.contains("Sem favorecido"));

        // isolation: second company
        let (s, _, b) = api
            .call(
                "POST",
                "/companies",
                t,
                None,
                Some(json!({
            "name": "Outra Empresa", "document": "11.444.777/0001-61", "kind": "grain_merchant" })),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{b}");
        let other = b["data"]["id"].as_str().unwrap().to_string();
        let o = Some(other.as_str());
        let (s, _, r) = api.call("GET", &format!("/titles/{id}"), t, o, None).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{r}");
        let (s, _, r) = api
            .call(
                "PATCH",
                &format!("/titles/{id}"),
                t,
                o,
                Some(json!({ "partner_id": joao })),
            )
            .await;
        assert!(
            s == StatusCode::NOT_FOUND || s == StatusCode::UNPROCESSABLE_ENTITY,
            "{s} {r}"
        );
        let (_, _, l) = api.call("GET", "/titles?per_page=100", t, o, None).await;
        assert_eq!(l["meta"]["total"], 0, "{l}");
        let (_, _, recs_o) = api
            .call(
                "GET",
                &format!("/change-records?entity_id={id}"),
                t,
                o,
                None,
            )
            .await;
        assert_eq!(recs_o["meta"]["total"], 0, "{recs_o}");
        // payee from company A used in company B is refused
        let energy_b = qa_category(&api, &token, &other, "Energia").await;
        let (s, _, r) = api
            .call(
                "POST",
                "/titles",
                t,
                o,
                Some(qa_title("payable", &energy_b, Some(json!(joao)), 100)),
            )
            .await;
        assert!(
            s == StatusCode::UNPROCESSABLE_ENTITY || s == StatusCode::NOT_FOUND,
            "{s} {r}"
        );
        // B can create its own payee-less payable; A unaffected
        let (s, _, r) = api
            .call(
                "POST",
                "/titles",
                t,
                o,
                Some(qa_title("payable", &energy_b, None, 100)),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{r}");
        let (_, _, l) = api.call("GET", "/titles?per_page=100", t, c, None).await;
        assert_eq!(l["meta"]["total"], 1, "{l}");
    }

    #[sqlx::test]
    async fn qa73_assistant_reads_and_previews(pool: PgPool) {
        let Connected {
            api,
            session,
            company,
            access,
        } = connect_assistant_with(pool, "partners_titles").await;
        let c = Some(company.as_str());
        let s_ = Some(session.as_str());
        let energy = qa_category(&api, &session, &company, "Energia").await;
        let joao = qa_partner(&api, &session, &company, "Joao QA", "529.982.247-25").await;
        let (st, _, a) = api
            .call(
                "POST",
                "/titles",
                s_,
                c,
                Some(qa_title("payable", &energy, None, 10_000)),
            )
            .await;
        assert_eq!(st, StatusCode::CREATED, "{a}");
        let id = a["data"]["id"].as_str().unwrap().to_string();
        // assistant read path (raw API shape the MCP privacy layer labels)
        let (st, body) = mcp_get(&api.router, "/titles", &access, Some(MCP_SECRET)).await;
        assert_eq!(st, StatusCode::OK, "{body}");
        println!("assistant list: {body}");
        assert!(body["data"][0]["partner_id"].is_null());
        // assistant preview + confirmed create without payee, then set, then clear
        let payload = qa_title("payable", &energy, None, 7_000);
        let (st, b) = confirmed_send(&api, &access, "POST", "/titles", payload).await;
        assert_eq!(
            st,
            StatusCode::CREATED,
            "assistant create without payee: {b}"
        );
        let (st, b) = confirmed_send(
            &api,
            &access,
            "PATCH",
            &format!("/titles/{id}"),
            json!({ "partner_id": joao }),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "assistant set payee: {b}");
        let (st, b) = confirmed_send(
            &api,
            &access,
            "PATCH",
            &format!("/titles/{id}"),
            json!({ "partner_id": null }),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "assistant clear payee: {b}");
        // receivable without payee through assistant
        let income = qa_category(&api, &session, &company, "Outras receitas").await;
        let (st, b) = confirmed_send(
            &api,
            &access,
            "POST",
            "/titles",
            qa_title("receivable", &income, None, 100),
        )
        .await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
        // audit record carries the assistant path and partner null
        api.dispatcher.deliver_pending().await;
        let (st, _, recs) = api
            .call(
                "GET",
                &format!("/change-records?entity_id={id}&per_page=100"),
                s_,
                c,
                None,
            )
            .await;
        assert_eq!(st, StatusCode::OK);
        println!("assistant change records: {recs}");
    }

    #[sqlx::test]
    async fn qa73_migration_down_refuses_while_payee_less_titles_exist_then_up_again(pool: PgPool) {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let c = Some(company.as_str());
        let t = Some(token.as_str());
        let energy = qa_category(&api, &token, &company, "Energia").await;
        let joao = qa_partner(&api, &token, &company, "Joao QA", "529.982.247-25").await;
        let (_, _, a) = api
            .call(
                "POST",
                "/titles",
                t,
                c,
                Some(qa_title("payable", &energy, Some(json!(joao)), 100)),
            )
            .await;
        let (_, _, b) = api
            .call(
                "POST",
                "/titles",
                t,
                c,
                Some(qa_title("payable", &energy, None, 100)),
            )
            .await;
        let down = include_str!(
            "../../crates/finance/migrations/20261105090000_allow_payables_without_payee.down.sql"
        );
        let up = include_str!(
            "../../crates/finance/migrations/20261105090000_allow_payables_without_payee.up.sql"
        );
        // down refuses while a payee-less title exists
        let r = sqlx::raw_sql(down).execute(&api.pool).await;
        let err = r.expect_err("down must refuse").to_string();
        println!("down refusal: {err}");
        assert!(err.contains("cannot be reverted"));
        // schema intact after the refusal
        let nullable: String = sqlx::query_scalar("SELECT is_nullable FROM information_schema.columns WHERE table_schema='finance' AND table_name='titles' AND column_name='partner_id'")
            .fetch_one(&api.pool).await.unwrap();
        assert_eq!(nullable, "YES");
        // give the payee-less title a payee (existing rows untouched elsewhere) then down works
        let bid = b["data"]["id"].as_str().unwrap();
        sqlx::query("UPDATE finance.titles SET partner_id = $1::uuid WHERE id = $2::uuid")
            .bind(&joao)
            .bind(bid)
            .execute(&api.pool)
            .await
            .unwrap();
        sqlx::raw_sql(down).execute(&api.pool).await.unwrap();
        let nullable: String = sqlx::query_scalar("SELECT is_nullable FROM information_schema.columns WHERE table_schema='finance' AND table_name='titles' AND column_name='partner_id'")
            .fetch_one(&api.pool).await.unwrap();
        assert_eq!(nullable, "NO");
        let checks: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_constraint WHERE conname='titles_partner_check'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(checks, 0);
        // existing rows untouched
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.titles WHERE id = $1::uuid AND partner_id = $2::uuid",
        )
        .bind(a["data"]["id"].as_str().unwrap())
        .bind(&joao)
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(n, 1);
        // up again
        sqlx::raw_sql(up).execute(&api.pool).await.unwrap();
        let (s, _, r) = api
            .call(
                "POST",
                "/titles",
                t,
                c,
                Some(qa_title("payable", &energy, None, 100)),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{r}");
    }
}

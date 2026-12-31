mod cost;
mod dryer;
mod shift;
mod silo;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, patch, post};
use serde::{Deserialize, Deserializer};
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::repositories::traits::DryingCostItemRepository;
use crate::application::usecases::cost_item::get::GetDryingCostItemsUseCase;
use crate::application::usecases::cost_item::update::UpdateDryingCostItemsUseCase;
use crate::application::usecases::dryer::get::GetDryerUseCase;
use crate::application::usecases::dryer::list::ListDryersUseCase;
use crate::application::usecases::dryer::purge::PurgeDryerUseCase;
use crate::application::usecases::dryer::register::RegisterDryerUseCase;
use crate::application::usecases::dryer::remove::RemoveDryerUseCase;
use crate::application::usecases::dryer::update::UpdateDryerUseCase;
use crate::application::usecases::reading::add::AddReadingUseCase;
use crate::application::usecases::reading::remove::RemoveReadingUseCase;
use crate::application::usecases::reading::update::UpdateReadingUseCase;
use crate::application::usecases::report::cost::DryingCostReportUseCase;
use crate::application::usecases::shift::ShiftSources;
use crate::application::usecases::shift::get::GetShiftUseCase;
use crate::application::usecases::shift::list::ListShiftsUseCase;
use crate::application::usecases::shift::purge::PurgeShiftUseCase;
use crate::application::usecases::shift::register::RegisterShiftUseCase;
use crate::application::usecases::shift::remove::RemoveShiftUseCase;
use crate::application::usecases::shift::update::UpdateShiftUseCase;
use crate::application::usecases::silo::get::GetSiloUseCase;
use crate::application::usecases::silo::list::ListSilosUseCase;
use crate::application::usecases::silo::purge::PurgeSiloUseCase;
use crate::application::usecases::silo::register::RegisterSiloUseCase;
use crate::application::usecases::silo::remove::RemoveSiloUseCase;
use crate::application::usecases::silo::update::UpdateSiloUseCase;
use crate::infra::clock::SystemClock;
use crate::infra::database::cost_item_repository::PgDryingCostItemRepository;
use crate::infra::database::dryer_repository::PgDryerRepository;
use crate::infra::database::shift_repository::PgShiftRepository;
use crate::infra::database::silo_repository::PgSiloRepository;

struct UseCases {
    get_cost_items: GetDryingCostItemsUseCase,
    update_cost_items: UpdateDryingCostItemsUseCase,
    cost_report: DryingCostReportUseCase,
    register_dryer: RegisterDryerUseCase,
    list_dryers: ListDryersUseCase,
    get_dryer: GetDryerUseCase,
    update_dryer: UpdateDryerUseCase,
    remove_dryer: RemoveDryerUseCase,
    purge_dryer: PurgeDryerUseCase,
    register_silo: RegisterSiloUseCase,
    list_silos: ListSilosUseCase,
    get_silo: GetSiloUseCase,
    update_silo: UpdateSiloUseCase,
    remove_silo: RemoveSiloUseCase,
    purge_silo: PurgeSiloUseCase,
    register_shift: RegisterShiftUseCase,
    list_shifts: ListShiftsUseCase,
    get_shift: GetShiftUseCase,
    update_shift: UpdateShiftUseCase,
    remove_shift: RemoveShiftUseCase,
    purge_shift: PurgeShiftUseCase,
    add_reading: AddReadingUseCase,
    update_reading: UpdateReadingUseCase,
    remove_reading: RemoveReadingUseCase,
}

type DryingState = axum::extract::State<Arc<UseCases>>;

fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

pub fn router(
    pool: PgPool,
    finance: Arc<dyn FinanceDirectory>,
    tickets: Arc<dyn TicketDirectory>,
    products: Arc<dyn ProductCatalog>,
    memberships: Arc<dyn MembershipDirectory>,
) -> Router {
    let cost_items: Arc<dyn DryingCostItemRepository> =
        Arc::new(PgDryingCostItemRepository::new(pool.clone()));
    let dryers = Arc::new(PgDryerRepository::new(pool.clone()));
    let silos = Arc::new(PgSiloRepository::new(pool.clone()));
    let sources = ShiftSources {
        shift_repository: Arc::new(PgShiftRepository::new(pool)),
        dryer_repository: dryers.clone(),
        silo_repository: silos.clone(),
        membership_directory: memberships,
        product_catalog: products.clone(),
        clock: Arc::new(SystemClock),
    };

    let usecases = UseCases {
        get_cost_items: GetDryingCostItemsUseCase::new(cost_items.clone(), finance.clone()),
        update_cost_items: UpdateDryingCostItemsUseCase::new(cost_items.clone(), finance.clone()),
        cost_report: DryingCostReportUseCase::new(
            cost_items,
            finance,
            tickets,
            products,
            sources.clock.clone(),
        ),
        register_dryer: RegisterDryerUseCase::new(dryers.clone()),
        list_dryers: ListDryersUseCase::new(dryers.clone()),
        get_dryer: GetDryerUseCase::new(dryers.clone()),
        update_dryer: UpdateDryerUseCase::new(dryers.clone()),
        remove_dryer: RemoveDryerUseCase::new(dryers.clone()),
        purge_dryer: PurgeDryerUseCase::new(dryers),
        register_silo: RegisterSiloUseCase::new(silos.clone()),
        list_silos: ListSilosUseCase::new(silos.clone()),
        get_silo: GetSiloUseCase::new(silos.clone()),
        update_silo: UpdateSiloUseCase::new(silos.clone()),
        remove_silo: RemoveSiloUseCase::new(silos.clone()),
        purge_silo: PurgeSiloUseCase::new(silos),
        register_shift: RegisterShiftUseCase::new(sources.clone()),
        list_shifts: ListShiftsUseCase::new(sources.clone()),
        get_shift: GetShiftUseCase::new(sources.clone()),
        update_shift: UpdateShiftUseCase::new(sources.clone()),
        remove_shift: RemoveShiftUseCase::new(sources.clone()),
        purge_shift: PurgeShiftUseCase::new(sources.clone()),
        add_reading: AddReadingUseCase::new(sources.clone()),
        update_reading: UpdateReadingUseCase::new(sources.clone()),
        remove_reading: RemoveReadingUseCase::new(sources),
    };

    Router::new()
        .route(
            "/drying/cost-items",
            get(cost::get_items).put(cost::update_items),
        )
        .route("/drying/reports/cost", get(cost::report))
        .route("/dryers", post(dryer::register).get(dryer::list))
        .route(
            "/dryers/{id}",
            get(dryer::get).patch(dryer::update).delete(dryer::remove),
        )
        .route("/dryers/{id}/purge", post(dryer::purge))
        .route("/silos", post(silo::register).get(silo::list))
        .route(
            "/silos/{id}",
            get(silo::get).patch(silo::update).delete(silo::remove),
        )
        .route("/silos/{id}/purge", post(silo::purge))
        .route("/drying-shifts", post(shift::register).get(shift::list))
        .route(
            "/drying-shifts/{id}",
            get(shift::get).patch(shift::update).delete(shift::remove),
        )
        .route("/drying-shifts/{id}/purge", post(shift::purge))
        .route("/drying-shifts/{id}/readings", post(shift::add_reading))
        .route(
            "/drying-shifts/{id}/readings/{reading_id}",
            patch(shift::update_reading).delete(shift::remove_reading),
        )
        .with_state(Arc::new(usecases))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        cost::get_items,
        cost::update_items,
        cost::report,
        dryer::register,
        dryer::list,
        dryer::get,
        dryer::update,
        dryer::remove,
        dryer::purge,
        silo::register,
        silo::list,
        silo::get,
        silo::update,
        silo::remove,
        silo::purge,
        shift::register,
        shift::list,
        shift::get,
        shift::update,
        shift::remove,
        shift::purge,
        shift::add_reading,
        shift::update_reading,
        shift::remove_reading,
    ),
    components(schemas(
        cost::CostItemInput,
        cost::UpdateCostItemsBody,
        cost::CostItemData,
        cost::CostItemsData,
        cost::CostItemsBody,
        cost::ReportItemData,
        cost::ReportProductData,
        cost::CostReportData,
        cost::CostReportBody,
        dryer::RegisterDryerBody,
        dryer::UpdateDryerBody,
        dryer::DryerData,
        dryer::DryerBody,
        dryer::DryerListBody,
        silo::RegisterSiloBody,
        silo::UpdateSiloBody,
        silo::SiloData,
        silo::SiloBody,
        silo::SiloListBody,
        shift::ShiftPeriodData,
        shift::ReadingBody,
        shift::RegisterShiftBody,
        shift::UpdateShiftBody,
        shift::UpdateReadingBody,
        shift::ReadingData,
        shift::ShiftSummaryData,
        shift::ShiftData,
        shift::ShiftBody,
        shift::ShiftListBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "drying", description = "The drying and cleaning cost per saca, and the drying log"))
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

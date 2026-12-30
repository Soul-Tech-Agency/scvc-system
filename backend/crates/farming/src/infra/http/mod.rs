mod application;
#[cfg(test)]
mod application_tests;
mod costs;
mod field;
mod harvest_record;
#[cfg(test)]
mod harvest_record_tests;
mod machine;
mod planting;
mod property;
#[cfg(test)]
mod register_retry_tests;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, patch, post};
use serde::{Deserialize, Deserializer};
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::grain_merchant_tickets::GrainMerchantTickets;
use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::stock_directory::StockDirectory;
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::application::ApplicationDeps;
use crate::application::usecases::application::cancel::CancelApplicationUseCase;
use crate::application::usecases::application::get::GetApplicationUseCase;
use crate::application::usecases::application::list::ListApplicationsUseCase;
use crate::application::usecases::application::register::RegisterApplicationUseCase;
use crate::application::usecases::application::resend::ResendApplicationUseCase;
use crate::application::usecases::field::get::GetFieldUseCase;
use crate::application::usecases::field::list::ListFieldsUseCase;
use crate::application::usecases::field::purge::PurgeFieldUseCase;
use crate::application::usecases::field::register::RegisterFieldUseCase;
use crate::application::usecases::field::remove::RemoveFieldUseCase;
use crate::application::usecases::field::update::UpdateFieldUseCase;
use crate::application::usecases::harvest_comparison::HarvestComparisonUseCase;
use crate::application::usecases::harvest_record::HarvestRecordDeps;
use crate::application::usecases::harvest_record::get::GetHarvestRecordUseCase;
use crate::application::usecases::harvest_record::list::ListHarvestRecordsUseCase;
use crate::application::usecases::harvest_record::merchant_tickets::ListMerchantTicketsUseCase;
use crate::application::usecases::harvest_record::purge::PurgeHarvestRecordUseCase;
use crate::application::usecases::harvest_record::register::RegisterHarvestRecordUseCase;
use crate::application::usecases::harvest_record::remove::RemoveHarvestRecordUseCase;
use crate::application::usecases::harvest_record::update::UpdateHarvestRecordUseCase;
use crate::application::usecases::machine::list::ListMachinesUseCase;
use crate::application::usecases::machine::register::RegisterMachineUseCase;
use crate::application::usecases::machine::update::UpdateMachineUseCase;
use crate::application::usecases::planting::PlantingDeps;
use crate::application::usecases::planting::get::GetPlantingUseCase;
use crate::application::usecases::planting::list::ListPlantingsUseCase;
use crate::application::usecases::planting::purge::PurgePlantingUseCase;
use crate::application::usecases::planting::register::RegisterPlantingUseCase;
use crate::application::usecases::planting::remove::RemovePlantingUseCase;
use crate::application::usecases::planting::update::UpdatePlantingUseCase;
use crate::application::usecases::planting_costs::PlantingCostsUseCase;
use crate::application::usecases::property::get::GetPropertyUseCase;
use crate::application::usecases::property::list::ListPropertiesUseCase;
use crate::application::usecases::property::purge::PurgePropertyUseCase;
use crate::application::usecases::property::register::RegisterPropertyUseCase;
use crate::application::usecases::property::remove::RemovePropertyUseCase;
use crate::application::usecases::property::update::UpdatePropertyUseCase;
use crate::infra::database::application_repository::PgApplicationRepository;
use crate::infra::database::field_repository::PgFieldRepository;
use crate::infra::database::harvest_record_repository::PgHarvestRecordRepository;
use crate::infra::database::machine_repository::PgMachineRepository;
use crate::infra::database::planting_repository::PgPlantingRepository;
use crate::infra::database::property_repository::PgPropertyRepository;

fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

struct UseCases {
    register_property: RegisterPropertyUseCase,
    list_properties: ListPropertiesUseCase,
    get_property: GetPropertyUseCase,
    update_property: UpdatePropertyUseCase,
    remove_property: RemovePropertyUseCase,
    purge_property: PurgePropertyUseCase,
    register_machine: RegisterMachineUseCase,
    list_machines: ListMachinesUseCase,
    update_machine: UpdateMachineUseCase,
    register_field: RegisterFieldUseCase,
    list_fields: ListFieldsUseCase,
    get_field: GetFieldUseCase,
    update_field: UpdateFieldUseCase,
    remove_field: RemoveFieldUseCase,
    purge_field: PurgeFieldUseCase,
    register_planting: RegisterPlantingUseCase,
    list_plantings: ListPlantingsUseCase,
    get_planting: GetPlantingUseCase,
    update_planting: UpdatePlantingUseCase,
    remove_planting: RemovePlantingUseCase,
    purge_planting: PurgePlantingUseCase,
    planting_costs: PlantingCostsUseCase,
    register_application: RegisterApplicationUseCase,
    list_applications: ListApplicationsUseCase,
    get_application: GetApplicationUseCase,
    resend_application: ResendApplicationUseCase,
    cancel_application: CancelApplicationUseCase,
    register_harvest_record: RegisterHarvestRecordUseCase,
    list_harvest_records: ListHarvestRecordsUseCase,
    list_merchant_tickets: ListMerchantTicketsUseCase,
    get_harvest_record: GetHarvestRecordUseCase,
    update_harvest_record: UpdateHarvestRecordUseCase,
    remove_harvest_record: RemoveHarvestRecordUseCase,
    purge_harvest_record: PurgeHarvestRecordUseCase,
    harvest_comparison: HarvestComparisonUseCase,
}

type FarmingState = axum::extract::State<Arc<UseCases>>;

pub struct Ports {
    pub harvests: Arc<dyn HarvestCatalog>,
    pub finance: Arc<dyn FinanceDirectory>,
    pub products: Arc<dyn ProductCatalog>,
    pub stock: Arc<dyn StockDirectory>,
    pub partners: Arc<dyn PartnerDirectory>,
    pub tickets: Arc<dyn GrainMerchantTickets>,
}

pub fn router(pool: PgPool, ports: Ports) -> Router {
    let properties: Arc<dyn PropertyRepository> = Arc::new(PgPropertyRepository::new(pool.clone()));
    let fields: Arc<dyn FieldRepository> = Arc::new(PgFieldRepository::new(pool.clone()));
    let machines = Arc::new(PgMachineRepository::new(pool.clone()));
    let plantings = Arc::new(PgPlantingRepository::new(pool.clone()));
    let applications = Arc::new(PgApplicationRepository::new(pool.clone()));
    let harvest_records = Arc::new(PgHarvestRecordRepository::new(pool));
    let deps = PlantingDeps {
        properties: properties.clone(),
        fields: fields.clone(),
        plantings: plantings.clone(),
        applications: applications.clone(),
        harvest_records: harvest_records.clone(),
        harvests: ports.harvests.clone(),
        finance: ports.finance.clone(),
    };
    let harvest_record_deps = HarvestRecordDeps {
        properties: properties.clone(),
        fields: fields.clone(),
        plantings: plantings.clone(),
        harvest_records: harvest_records.clone(),
        harvests: ports.harvests.clone(),
        partners: ports.partners,
        tickets: ports.tickets,
    };
    let application_deps = ApplicationDeps {
        properties: properties.clone(),
        fields: fields.clone(),
        plantings,
        machines: machines.clone(),
        applications,
        harvests: ports.harvests,
        products: ports.products,
        stock: ports.stock.clone(),
    };

    let usecases = UseCases {
        register_property: RegisterPropertyUseCase::new(properties.clone()),
        list_properties: ListPropertiesUseCase::new(properties.clone()),
        get_property: GetPropertyUseCase::new(properties.clone()),
        update_property: UpdatePropertyUseCase::new(properties.clone()),
        remove_property: RemovePropertyUseCase::new(properties.clone()),
        purge_property: PurgePropertyUseCase::new(properties.clone()),
        register_machine: RegisterMachineUseCase::new(machines.clone()),
        list_machines: ListMachinesUseCase::new(machines.clone()),
        update_machine: UpdateMachineUseCase::new(machines),
        register_field: RegisterFieldUseCase::new(properties.clone(), fields.clone()),
        list_fields: ListFieldsUseCase::new(properties.clone(), fields.clone()),
        get_field: GetFieldUseCase::new(properties.clone(), fields.clone()),
        update_field: UpdateFieldUseCase::new(properties.clone(), fields.clone()),
        remove_field: RemoveFieldUseCase::new(properties.clone(), fields.clone()),
        purge_field: PurgeFieldUseCase::new(properties, fields),
        register_planting: RegisterPlantingUseCase::new(deps.clone()),
        list_plantings: ListPlantingsUseCase::new(deps.clone()),
        get_planting: GetPlantingUseCase::new(deps.clone()),
        update_planting: UpdatePlantingUseCase::new(deps.clone()),
        remove_planting: RemovePlantingUseCase::new(deps.clone()),
        purge_planting: PurgePlantingUseCase::new(deps.clone()),
        harvest_comparison: HarvestComparisonUseCase::new(deps, ports.stock.clone()),
        planting_costs: PlantingCostsUseCase::new(
            application_deps.clone(),
            ports.finance,
            harvest_records,
        ),
        register_application: RegisterApplicationUseCase::new(application_deps.clone()),
        list_applications: ListApplicationsUseCase::new(application_deps.clone()),
        get_application: GetApplicationUseCase::new(application_deps.clone()),
        resend_application: ResendApplicationUseCase::new(application_deps.clone()),
        cancel_application: CancelApplicationUseCase::new(application_deps),
        register_harvest_record: RegisterHarvestRecordUseCase::new(harvest_record_deps.clone()),
        list_harvest_records: ListHarvestRecordsUseCase::new(harvest_record_deps.clone()),
        list_merchant_tickets: ListMerchantTicketsUseCase::new(harvest_record_deps.clone()),
        get_harvest_record: GetHarvestRecordUseCase::new(harvest_record_deps.clone()),
        update_harvest_record: UpdateHarvestRecordUseCase::new(harvest_record_deps.clone()),
        remove_harvest_record: RemoveHarvestRecordUseCase::new(harvest_record_deps.clone()),
        purge_harvest_record: PurgeHarvestRecordUseCase::new(harvest_record_deps),
    };

    Router::new()
        .route("/properties", post(property::register).get(property::list))
        .route(
            "/properties/{id}",
            get(property::get)
                .patch(property::update)
                .delete(property::remove),
        )
        .route("/properties/{id}/purge", post(property::purge))
        .route("/machines", post(machine::register).get(machine::list))
        .route("/machines/{id}", patch(machine::update))
        .route("/fields", post(field::register).get(field::list))
        .route(
            "/fields/{id}",
            get(field::get).patch(field::update).delete(field::remove),
        )
        .route("/fields/{id}/purge", post(field::purge))
        .route("/plantings", post(planting::register).get(planting::list))
        .route(
            "/plantings/{id}",
            get(planting::get)
                .patch(planting::update)
                .delete(planting::remove),
        )
        .route("/plantings/{id}/purge", post(planting::purge))
        .route("/plantings/{id}/costs", get(costs::planting_costs))
        .route(
            "/field-applications",
            post(application::register).get(application::list),
        )
        .route("/field-applications/{id}", get(application::get))
        .route("/field-applications/{id}/resend", post(application::resend))
        .route("/field-applications/{id}/cancel", post(application::cancel))
        .route(
            "/harvest-records",
            post(harvest_record::register).get(harvest_record::list),
        )
        .route(
            "/harvest-records/grain-merchant-tickets",
            get(harvest_record::list_grain_merchant_tickets),
        )
        .route(
            "/harvest-records/{id}",
            get(harvest_record::get)
                .patch(harvest_record::update)
                .delete(harvest_record::remove),
        )
        .route("/harvest-records/{id}/purge", post(harvest_record::purge))
        .route("/farming/reports/harvest", get(costs::harvest_comparison))
        .with_state(Arc::new(usecases))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        property::register,
        property::list,
        property::get,
        property::update,
        property::remove,
        property::purge,
        machine::register,
        machine::list,
        machine::update,
        field::register,
        field::list,
        field::get,
        field::update,
        field::remove,
        field::purge,
        planting::register,
        planting::list,
        planting::get,
        planting::update,
        planting::remove,
        planting::purge,
        costs::planting_costs,
        application::register,
        application::list,
        application::get,
        application::resend,
        application::cancel,
        harvest_record::register,
        harvest_record::list,
        harvest_record::list_grain_merchant_tickets,
        harvest_record::get,
        harvest_record::update,
        harvest_record::remove,
        harvest_record::purge,
        costs::harvest_comparison,
    ),
    components(schemas(
        property::RegisterPropertyBody,
        property::UpdatePropertyBody,
        property::PropertyData,
        property::PropertyBody,
        property::PropertyListBody,
        machine::MachineKindData,
        machine::RegisterMachineBody,
        machine::UpdateMachineBody,
        machine::MachineData,
        machine::MachineBody,
        machine::MachineListBody,
        field::RegisterFieldBody,
        field::UpdateFieldBody,
        field::FieldData,
        field::FieldBody,
        field::FieldListBody,
        planting::RegisterPlantingBody,
        planting::UpdatePlantingBody,
        planting::PlantingData,
        planting::PlantingBody,
        planting::PlantingListBody,
        costs::PlantingExpenseData,
        costs::PlantingCostsData,
        costs::PlantingCostsBody,
        costs::PlantingFiguresData,
        costs::HarvestComparisonRowData,
        costs::HarvestComparisonData,
        costs::HarvestComparisonBody,
        harvest_record::RegisterHarvestRecordBody,
        harvest_record::UpdateHarvestRecordBody,
        harvest_record::HarvestRecordData,
        harvest_record::HarvestRecordBody,
        harvest_record::HarvestRecordListBody,
        application::AreaUnitData,
        application::FieldOperationData,
        application::ApplicationStockStatusData,
        application::ApplicationItemBody,
        application::RegisterApplicationBody,
        application::ApplicationItemData,
        application::ApplicationData,
        application::ApplicationBody,
        application::ApplicationListBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "farming", description = "A farm's propriedades, talhões, plantios, machines, applications, colheitas, costs, and the safra's comparison"))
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

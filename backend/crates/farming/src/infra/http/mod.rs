mod field;
mod planting;
mod property;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use serde::{Deserialize, Deserializer};
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::field::get::GetFieldUseCase;
use crate::application::usecases::field::list::ListFieldsUseCase;
use crate::application::usecases::field::purge::PurgeFieldUseCase;
use crate::application::usecases::field::register::RegisterFieldUseCase;
use crate::application::usecases::field::remove::RemoveFieldUseCase;
use crate::application::usecases::field::update::UpdateFieldUseCase;
use crate::application::usecases::planting::PlantingDeps;
use crate::application::usecases::planting::get::GetPlantingUseCase;
use crate::application::usecases::planting::list::ListPlantingsUseCase;
use crate::application::usecases::planting::purge::PurgePlantingUseCase;
use crate::application::usecases::planting::register::RegisterPlantingUseCase;
use crate::application::usecases::planting::remove::RemovePlantingUseCase;
use crate::application::usecases::planting::update::UpdatePlantingUseCase;
use crate::application::usecases::property::get::GetPropertyUseCase;
use crate::application::usecases::property::list::ListPropertiesUseCase;
use crate::application::usecases::property::purge::PurgePropertyUseCase;
use crate::application::usecases::property::register::RegisterPropertyUseCase;
use crate::application::usecases::property::remove::RemovePropertyUseCase;
use crate::application::usecases::property::update::UpdatePropertyUseCase;
use crate::infra::database::field_repository::PgFieldRepository;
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
}

type FarmingState = axum::extract::State<Arc<UseCases>>;

pub fn router(
    pool: PgPool,
    harvests: Arc<dyn HarvestCatalog>,
    finance: Arc<dyn FinanceDirectory>,
) -> Router {
    let properties: Arc<dyn PropertyRepository> = Arc::new(PgPropertyRepository::new(pool.clone()));
    let fields: Arc<dyn FieldRepository> = Arc::new(PgFieldRepository::new(pool.clone()));
    let deps = PlantingDeps {
        properties: properties.clone(),
        fields: fields.clone(),
        plantings: Arc::new(PgPlantingRepository::new(pool)),
        harvests,
        finance,
    };

    let usecases = UseCases {
        register_property: RegisterPropertyUseCase::new(properties.clone()),
        list_properties: ListPropertiesUseCase::new(properties.clone()),
        get_property: GetPropertyUseCase::new(properties.clone()),
        update_property: UpdatePropertyUseCase::new(properties.clone()),
        remove_property: RemovePropertyUseCase::new(properties.clone()),
        purge_property: PurgePropertyUseCase::new(properties.clone()),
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
        purge_planting: PurgePlantingUseCase::new(deps),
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
    ),
    components(schemas(
        property::RegisterPropertyBody,
        property::UpdatePropertyBody,
        property::PropertyData,
        property::PropertyBody,
        property::PropertyListBody,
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
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "farming", description = "A farm's propriedades, talhões, and plantios"))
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

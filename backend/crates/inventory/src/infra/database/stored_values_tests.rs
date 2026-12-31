use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use sqlx::PgPool;

use super::testing::migrate;
use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;
use crate::enterprise::value_objects::harvest_season::HarvestSeason;
use crate::enterprise::value_objects::movement::origin::OriginKind;
use crate::enterprise::value_objects::product::category::ProductCategory;
use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;
use crate::enterprise::value_objects::product::sub_items::{
    AgrochemicalType, BiologicalType, FeedType, FertilizerType, FuelType, LubricantType,
    PackagingType, PartType, PpeType, SoilAmendmentType, VeterinaryType,
};

include!("../../../../shared_kernel/testing/stored_values.rs");

#[sqlx::test(migrations = false)]
async fn every_value_the_code_writes_passes_its_check(pool: PgPool) {
    migrate(&pool).await;
    let mut stored = StoredValues::new(pool);
    stored
        .column(
            "inventory.grain_debt_actions.kind",
            all!(GrainDebtActionKind),
        )
        .await;
    stored.column("inventory.harvests.crop", all!(Crop)).await;
    stored
        .column("inventory.harvests.season", all!(HarvestSeason))
        .await;
    stored
        .column("inventory.movements.origin", all!(OriginKind))
        .await;
    stored
        .column("inventory.products.unit", all!(MeasurementUnit))
        .await;
    stored
        .column(
            "inventory.movements.kind",
            variants!(MovementKind: Entry, Exit, Transfer, Adjustment, Loss, Reversal)
                .map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "inventory.movements.transfer_purpose",
            variants!(TransferPurpose: Purchase, Sale, Correction, DebtWaived)
                .map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "inventory.write_idempotency.caller_kind",
            ["user", "integration"],
        )
        .await;
    let mut products = vec![ProductCategory::Other];
    products.extend(Crop::ALL.iter().copied().map(ProductCategory::Grain));
    products.extend(Crop::ALL.iter().copied().map(ProductCategory::Seed));
    products.extend(
        FertilizerType::ALL
            .iter()
            .copied()
            .map(ProductCategory::Fertilizer),
    );
    products.extend(
        SoilAmendmentType::ALL
            .iter()
            .copied()
            .map(ProductCategory::SoilAmendment),
    );
    products.extend(
        AgrochemicalType::ALL
            .iter()
            .copied()
            .map(ProductCategory::Agrochemical),
    );
    products.extend(
        BiologicalType::ALL
            .iter()
            .copied()
            .map(ProductCategory::Biological),
    );
    products.extend(
        FeedType::ALL
            .iter()
            .copied()
            .map(ProductCategory::AnimalFeed),
    );
    products.extend(
        VeterinaryType::ALL
            .iter()
            .copied()
            .map(ProductCategory::Veterinary),
    );
    products.extend(FuelType::ALL.iter().copied().map(ProductCategory::Fuel));
    products.extend(
        LubricantType::ALL
            .iter()
            .copied()
            .map(ProductCategory::Lubricant),
    );
    products.extend(
        PackagingType::ALL
            .iter()
            .copied()
            .map(ProductCategory::Packaging),
    );
    products.extend(PartType::ALL.iter().copied().map(ProductCategory::Parts));
    products.extend(PpeType::ALL.iter().copied().map(ProductCategory::Ppe));
    for product in products {
        match product {
            ProductCategory::Grain(_)
            | ProductCategory::Seed(_)
            | ProductCategory::Fertilizer(_)
            | ProductCategory::SoilAmendment(_)
            | ProductCategory::Agrochemical(_)
            | ProductCategory::Biological(_)
            | ProductCategory::AnimalFeed(_)
            | ProductCategory::Veterinary(_)
            | ProductCategory::Fuel(_)
            | ProductCategory::Lubricant(_)
            | ProductCategory::Packaging(_)
            | ProductCategory::Parts(_)
            | ProductCategory::Ppe(_)
            | ProductCategory::Other => {}
        }
        stored
            .row(
                "inventory.products.category",
                [product.category()],
                &[("subcategory", product.subcategory())],
            )
            .await;
    }
    stored.assert();
}

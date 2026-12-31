use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::product::category::ProductCategory;
use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;
use crate::enterprise::value_objects::product::normalized_name::NormalizedName;
use crate::enterprise::value_objects::text::NAME;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Product {
    id: Uuid,
    company_id: Uuid,
    name: String,
    normalized_name: NormalizedName,
    category: ProductCategory,
    unit: MeasurementUnit,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct ProductRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub category: ProductCategory,
    pub unit: MeasurementUnit,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn check_unit(category: &ProductCategory, unit: MeasurementUnit) -> Result<(), DomainError> {
    if category.allows(unit) {
        Ok(())
    } else {
        Err(DomainError::Invalid {
            field: "unit",
            message: "Esta unidade não é permitida para a categoria ou o tipo do produto."
                .to_string(),
        })
    }
}

impl Product {
    pub fn new(
        company_id: Uuid,
        name: &str,
        category: ProductCategory,
        unit: MeasurementUnit,
    ) -> Result<Self, DomainError> {
        let name = NAME.required(name)?;
        check_unit(&category, unit)?;

        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            normalized_name: NormalizedName::new(&name),
            name,
            category,
            unit,
            created_at: shared_kernel::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: ProductRecord) -> Result<Self, DomainError> {
        let name = NAME.required(&record.name)?;
        check_unit(&record.category, record.unit)?;

        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            normalized_name: NormalizedName::new(&name),
            name,
            category: record.category,
            unit: record.unit,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn normalized_name(&self) -> &NormalizedName {
        &self.normalized_name
    }

    pub fn category(&self) -> &ProductCategory {
        &self.category
    }

    pub fn unit(&self) -> MeasurementUnit {
        self.unit
    }

    pub fn is_grain(&self) -> bool {
        self.category.is_grain()
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    #[cfg(test)]
    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        let name = NAME.required(name)?;
        self.normalized_name = NormalizedName::new(&name);
        self.name = name;
        Ok(())
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::crop::Crop;
    use crate::enterprise::value_objects::product::sub_items::FuelType;

    fn diesel() -> Product {
        Product::new(
            Uuid::now_v7(),
            " Diesel S10 ",
            ProductCategory::Fuel(FuelType::DieselS10),
            MeasurementUnit::Liter,
        )
        .unwrap()
    }

    #[test]
    fn a_new_product_has_a_trimmed_name_and_is_not_removed() {
        let product = diesel();

        assert_eq!(product.name(), "Diesel S10");
        assert_eq!(product.normalized_name().as_str(), "diesel s10");
        assert_eq!(product.id().get_version_num(), 7);
        assert!(!product.is_removed());
    }

    #[test]
    fn refuses_a_unit_the_category_does_not_allow() {
        assert!(matches!(
            Product::new(
                Uuid::now_v7(),
                "Soja",
                ProductCategory::Grain(Crop::Soybean),
                MeasurementUnit::Unit
            ),
            Err(DomainError::Invalid { field: "unit", .. })
        ));
    }

    #[test]
    fn refuses_a_unit_the_fuel_does_not_allow() {
        assert!(matches!(
            Product::new(
                Uuid::now_v7(),
                "Diesel",
                ProductCategory::Fuel(FuelType::DieselS10),
                MeasurementUnit::Kilogram
            ),
            Err(DomainError::Invalid { field: "unit", .. })
        ));
    }

    #[test]
    fn refuses_an_empty_name() {
        assert!(matches!(
            Product::new(
                Uuid::now_v7(),
                "  ",
                ProductCategory::Other,
                MeasurementUnit::Unit
            ),
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn rename_changes_only_the_name() {
        let mut product = diesel();
        let before = product.clone();

        product.rename("Diesel comum").unwrap();

        assert_eq!(product.name(), "Diesel comum");
        assert_eq!(product.category(), before.category());
        assert_eq!(product.unit(), before.unit());
        assert!(product.rename("").is_err());
    }

    #[test]
    fn remove_keeps_the_first_removal_time() {
        let mut product = diesel();
        product.remove();
        let removed_at = product.deleted_at();

        product.remove();

        assert!(removed_at.is_some());
        assert_eq!(product.deleted_at(), removed_at);
    }
}

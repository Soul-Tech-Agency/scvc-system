use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{micros, required_name};
use crate::enterprise::value_objects::{MeasurementUnit, ProductCategory, normalize_name};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Product {
    id: Uuid,
    company_id: Uuid,
    name: String,
    normalized_name: String,
    category: ProductCategory,
    unit: MeasurementUnit,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl Product {
    pub(crate) fn new(
        company_id: Uuid,
        name: &str,
        category: ProductCategory,
        unit: MeasurementUnit,
    ) -> Result<Self, DomainError> {
        if !category.allows(unit) {
            return Err(DomainError::invalid(
                "unit",
                "Esta unidade não é permitida para a categoria do produto.",
            ));
        }
        let name = required_name(name)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            normalized_name: normalize_name(&name),
            name,
            category,
            unit,
            created_at: micros(Utc::now()),
            deleted_at: None,
        })
    }

    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        name: &str,
        category: ProductCategory,
        unit: MeasurementUnit,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        let mut product = Self::new(company_id, name, category, unit)?;
        product.id = id;
        product.created_at = created_at;
        product.deleted_at = deleted_at;
        Ok(product)
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn normalized_name(&self) -> &str {
        &self.normalized_name
    }

    pub(crate) fn category(&self) -> ProductCategory {
        self.category
    }

    pub(crate) fn unit(&self) -> MeasurementUnit {
        self.unit
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub(crate) fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        let name = required_name(name)?;
        self.normalized_name = normalize_name(&name);
        self.name = name;
        Ok(())
    }

    pub(crate) fn remove(&mut self, at: DateTime<Utc>) {
        self.deleted_at = Some(micros(at));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::enterprise::value_objects::{Crop, FuelType};

    pub(crate) fn soybean(company_id: Uuid) -> Product {
        Product::new(
            company_id,
            "Soja",
            ProductCategory::Grain(Crop::Soybean),
            MeasurementUnit::Kilogram,
        )
        .unwrap()
    }

    pub(crate) fn soybean_seed(company_id: Uuid) -> Product {
        Product::new(
            company_id,
            "Semente de soja",
            ProductCategory::Seed(Crop::Soybean),
            MeasurementUnit::Kilogram,
        )
        .unwrap()
    }

    pub(crate) fn diesel(company_id: Uuid) -> Product {
        Product::new(
            company_id,
            "Diesel S10",
            ProductCategory::Fuel(FuelType::DieselS10),
            MeasurementUnit::Liter,
        )
        .unwrap()
    }

    #[test]
    fn new_trims_the_name_and_normalizes_it() {
        let product = Product::new(
            Uuid::now_v7(),
            "  Óleo Hidráulico ",
            ProductCategory::Other,
            MeasurementUnit::Liter,
        )
        .unwrap();

        assert_eq!(product.name(), "Óleo Hidráulico");
        assert_eq!(product.normalized_name(), "oleo hidraulico");
    }

    #[test]
    fn rejects_an_empty_name() {
        assert!(matches!(
            Product::new(
                Uuid::now_v7(),
                " ",
                ProductCategory::Other,
                MeasurementUnit::Unit
            ),
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn rejects_a_unit_the_category_does_not_allow() {
        assert!(matches!(
            Product::new(
                Uuid::now_v7(),
                "Soja",
                ProductCategory::Grain(Crop::Soybean),
                MeasurementUnit::Liter
            ),
            Err(DomainError::Invalid { field: "unit", .. })
        ));
    }

    #[test]
    fn rename_changes_only_the_name() {
        let mut product = diesel(Uuid::now_v7());

        product.rename("Diesel da fazenda").unwrap();

        assert_eq!(product.name(), "Diesel da fazenda");
        assert_eq!(product.unit(), MeasurementUnit::Liter);
        assert!(product.rename("").is_err());
    }
}

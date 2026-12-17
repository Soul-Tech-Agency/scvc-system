use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::product::Product;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockBalance {
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    value: i64,
}

pub struct StockBalanceRecord {
    pub company_id: Uuid,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub value: i64,
}

impl StockBalance {
    pub fn restore(record: StockBalanceRecord) -> Result<Self, DomainError> {
        if (record.quantity < 0 && record.value != 0) || record.value < 0 {
            return Err(DomainError::Invalid {
                field: "quantity",
                message: "Um saldo negativo não pode ter valor.".to_string(),
            });
        }
        Ok(Self {
            company_id: record.company_id,
            product_id: record.product_id,
            owner_id: record.owner_id,
            harvest_id: record.harvest_id,
            quantity: record.quantity,
            value: record.value,
        })
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn owner_id(&self) -> Option<Uuid> {
        self.owner_id
    }

    pub fn harvest_id(&self) -> Option<Uuid> {
        self.harvest_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn value(&self) -> i64 {
        self.value
    }

    pub fn is_negative(&self) -> bool {
        self.quantity < 0
    }

    pub fn average_cost(&self, product: &Product) -> Option<i64> {
        if product.is_grain() || self.quantity <= 0 {
            return None;
        }
        let numerator = i128::from(self.value) * i128::from(product.unit().smallest_units());
        let denominator = i128::from(self.quantity);
        i64::try_from((2 * numerator + denominator) / (2 * denominator)).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::crop::Crop;
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;
    use crate::enterprise::value_objects::product::sub_items::{FuelType, PartType};

    fn balance(quantity: i64, value: i64) -> StockBalance {
        StockBalance::restore(StockBalanceRecord {
            company_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            owner_id: None,
            harvest_id: None,
            quantity,
            value,
        })
        .unwrap()
    }

    fn product(category: ProductCategory, unit: MeasurementUnit) -> Product {
        Product::new(Uuid::now_v7(), "Produto", category, unit).unwrap()
    }

    #[test]
    fn the_average_cost_is_per_liter_kilogram_or_unit_in_cents() {
        let diesel = product(
            ProductCategory::Fuel(FuelType::DieselS10),
            MeasurementUnit::Liter,
        );
        let filter = product(
            ProductCategory::Parts(PartType::Filter),
            MeasurementUnit::Unit,
        );

        assert_eq!(
            balance(3_000_000, 1_830_000).average_cost(&diesel),
            Some(610)
        );
        assert_eq!(balance(3, 1_000).average_cost(&filter), Some(333));
    }

    #[test]
    fn the_average_cost_rounds_half_up() {
        let filter = product(
            ProductCategory::Parts(PartType::Filter),
            MeasurementUnit::Unit,
        );

        assert_eq!(balance(2, 5).average_cost(&filter), Some(3));
        assert_eq!(balance(4, 5).average_cost(&filter), Some(1));
    }

    #[test]
    fn grain_and_an_empty_balance_have_no_average_cost() {
        let soybean = product(
            ProductCategory::Grain(Crop::Soybean),
            MeasurementUnit::Kilogram,
        );
        let diesel = product(
            ProductCategory::Fuel(FuelType::DieselS10),
            MeasurementUnit::Liter,
        );

        assert_eq!(balance(1_000, 0).average_cost(&soybean), None);
        assert_eq!(balance(0, 0).average_cost(&diesel), None);
    }

    #[test]
    fn a_company_balance_without_value_may_be_negative() {
        let negative = StockBalance::restore(StockBalanceRecord {
            company_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            owner_id: None,
            harvest_id: None,
            quantity: -1,
            value: 0,
        })
        .unwrap();

        assert!(negative.is_negative());
    }

    #[test]
    fn a_negative_company_balance_with_value_cannot_be_restored() {
        assert!(
            StockBalance::restore(StockBalanceRecord {
                company_id: Uuid::now_v7(),
                product_id: Uuid::now_v7(),
                owner_id: None,
                harvest_id: None,
                quantity: -1,
                value: 10,
            })
            .is_err()
        );
    }

    #[test]
    fn a_negative_value_cannot_be_restored() {
        assert!(
            StockBalance::restore(StockBalanceRecord {
                company_id: Uuid::now_v7(),
                product_id: Uuid::now_v7(),
                owner_id: None,
                harvest_id: None,
                quantity: 10,
                value: -1,
            })
            .is_err()
        );
    }

    #[test]
    fn a_partners_balance_without_value_may_be_negative() {
        let negative = StockBalance::restore(StockBalanceRecord {
            company_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            owner_id: Some(Uuid::now_v7()),
            harvest_id: None,
            quantity: -1_000,
            value: 0,
        })
        .unwrap();

        assert!(negative.is_negative());
        assert!(!balance(0, 0).is_negative());
        assert!(
            StockBalance::restore(StockBalanceRecord {
                company_id: Uuid::now_v7(),
                product_id: Uuid::now_v7(),
                owner_id: Some(Uuid::now_v7()),
                harvest_id: None,
                quantity: -1,
                value: 10,
            })
            .is_err()
        );
    }
}

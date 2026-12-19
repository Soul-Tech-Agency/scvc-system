use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResidueSetting {
    grain_product_id: Uuid,
    residue_product_id: Option<Uuid>,
}

impl ResidueSetting {
    pub fn restore(grain_product_id: Uuid, residue_product_id: Option<Uuid>) -> Self {
        Self {
            grain_product_id,
            residue_product_id,
        }
    }

    pub fn configure(grain: &Product, residue: Option<&Product>) -> Result<Self, DomainError> {
        if !grain.is_grain() {
            return Err(DomainError::Invalid {
                field: "grain_product_id",
                message: "Só produtos de grão têm produto do resíduo da limpeza.".to_string(),
            });
        }
        if let Some(residue) = residue {
            if residue.id() == grain.id() {
                return Err(DomainError::Invalid {
                    field: "residue_product_id",
                    message: "O produto do resíduo não pode ser o próprio grão.".to_string(),
                });
            }
            if residue.company_id() != grain.company_id() {
                return Err(DomainError::Invalid {
                    field: "residue_product_id",
                    message: "O produto do resíduo precisa ser desta companhia.".to_string(),
                });
            }
            if residue.is_grain() {
                return Err(DomainError::Invalid {
                    field: "residue_product_id",
                    message: "O produto do resíduo não pode ser um produto de grão.".to_string(),
                });
            }
            if residue.unit() != MeasurementUnit::Kilogram {
                return Err(DomainError::Rule {
                    code: "product_not_in_kilograms",
                    message: "O produto do resíduo precisa ser medido em quilos.".to_string(),
                });
            }
        }

        Ok(Self {
            grain_product_id: grain.id(),
            residue_product_id: residue.map(Product::id),
        })
    }

    pub fn grain_product_id(&self) -> Uuid {
        self.grain_product_id
    }

    pub fn residue_product_id(&self) -> Option<Uuid> {
        self.residue_product_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{diesel, soybean};
    use crate::enterprise::value_objects::crop::Crop;
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::sub_items::FeedType;

    fn product(company_id: Uuid, name: &str, category: ProductCategory) -> Product {
        Product::new(company_id, name, category, MeasurementUnit::Kilogram).unwrap()
    }

    fn soybean_meal(company_id: Uuid) -> Product {
        product(
            company_id,
            "Resíduo de Soja",
            ProductCategory::AnimalFeed(FeedType::SoybeanMeal),
        )
    }

    #[test]
    fn a_grain_takes_a_residue_product_in_kilograms() {
        let company_id = Uuid::now_v7();
        let (grain, residue) = (soybean(company_id), soybean_meal(company_id));

        let setting = ResidueSetting::configure(&grain, Some(&residue)).unwrap();

        assert_eq!(setting.grain_product_id(), grain.id());
        assert_eq!(setting.residue_product_id(), Some(residue.id()));
    }

    #[test]
    fn a_grain_may_clear_its_residue_product() {
        let grain = soybean(Uuid::now_v7());

        let setting = ResidueSetting::configure(&grain, None).unwrap();

        assert_eq!(setting.residue_product_id(), None);
    }

    #[test]
    fn only_a_grain_has_a_residue_product() {
        let company_id = Uuid::now_v7();
        let meal = soybean_meal(company_id);

        assert!(matches!(
            ResidueSetting::configure(&meal, Some(&soybean_meal(company_id))),
            Err(DomainError::Invalid {
                field: "grain_product_id",
                ..
            })
        ));
    }

    #[test]
    fn refuses_the_grain_as_its_own_residue() {
        let grain = soybean(Uuid::now_v7());

        assert!(matches!(
            ResidueSetting::configure(&grain, Some(&grain)),
            Err(DomainError::Invalid {
                field: "residue_product_id",
                ..
            })
        ));
    }

    #[test]
    fn refuses_a_residue_product_not_in_kilograms() {
        let company_id = Uuid::now_v7();

        assert!(matches!(
            ResidueSetting::configure(&soybean(company_id), Some(&diesel(company_id))),
            Err(DomainError::Rule {
                code: "product_not_in_kilograms",
                ..
            })
        ));
    }

    #[test]
    fn refuses_a_residue_product_of_another_company() {
        assert!(matches!(
            ResidueSetting::configure(
                &soybean(Uuid::now_v7()),
                Some(&soybean_meal(Uuid::now_v7()))
            ),
            Err(DomainError::Invalid {
                field: "residue_product_id",
                ..
            })
        ));
    }

    #[test]
    fn a_residue_product_is_never_a_grain_product() {
        let company_id = Uuid::now_v7();
        let corn = product(company_id, "Milho", ProductCategory::Grain(Crop::Corn));
        let corn_residue = product(
            company_id,
            "Milho quirera",
            ProductCategory::Grain(Crop::Corn),
        );

        assert!(matches!(
            ResidueSetting::configure(&corn, Some(&corn_residue)),
            Err(DomainError::Invalid {
                field: "residue_product_id",
                ..
            })
        ));
    }
}

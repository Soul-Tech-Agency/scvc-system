use uuid::Uuid;

use crate::enterprise::value_objects::commercial_unit::CommercialUnit;
use crate::enterprise::value_objects::ncm::Ncm;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductTax {
    company_id: Uuid,
    product_id: Uuid,
    ncm: Ncm,
    unit: CommercialUnit,
}

impl ProductTax {
    pub fn new(company_id: Uuid, product_id: Uuid, ncm: Ncm, unit: Option<CommercialUnit>) -> Self {
        Self {
            company_id,
            product_id,
            ncm,
            unit: unit.unwrap_or_else(CommercialUnit::kilogram),
        }
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn ncm(&self) -> &Ncm {
        &self.ncm
    }

    pub fn unit(&self) -> &CommercialUnit {
        &self.unit
    }

    pub fn change(&mut self, ncm: Option<Ncm>, unit: Option<CommercialUnit>) {
        if let Some(ncm) = ncm {
            self.ncm = ncm;
        }
        if let Some(unit) = unit {
            self.unit = unit;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unit_defaults_to_kilograms() {
        let tax = ProductTax::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Ncm::new("10059010").unwrap(),
            None,
        );

        assert_eq!(tax.unit().as_str(), "KG");
    }

    #[test]
    fn a_change_keeps_what_was_not_sent() {
        let mut tax = ProductTax::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Ncm::new("10059010").unwrap(),
            Some(CommercialUnit::new("SC").unwrap()),
        );

        tax.change(Some(Ncm::new("12019000").unwrap()), None);

        assert_eq!(tax.ncm().as_str(), "12019000");
        assert_eq!(tax.unit().as_str(), "SC");
    }
}

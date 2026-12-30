use rust_decimal::Decimal;
use shared_kernel::DomainError;
use shared_kernel::events::ResidueSkipped;
use uuid::Uuid;

use crate::enterprise::value_objects::weights::kilograms;

/// The entry of residue (quirera) in the company's own stock that came with the ticket's posting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TicketResidue {
    movement_id: Uuid,
    product_id: Uuid,
    grams: i64,
}

impl TicketResidue {
    pub fn new(movement_id: Uuid, product_id: Uuid, grams: i64) -> Result<Self, DomainError> {
        if grams <= 0 {
            return Err(DomainError::Invalid {
                field: "residue",
                message: "O resíduo deve ser maior que zero.".to_string(),
            });
        }
        Ok(Self {
            movement_id,
            product_id,
            grams,
        })
    }

    pub fn movement_id(&self) -> Uuid {
        self.movement_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn grams(&self) -> i64 {
        self.grams
    }

    pub fn kg(&self) -> Decimal {
        kilograms(self.grams)
    }
}

/// What the stock answered about the impurity of a load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResidueAnswer {
    Recorded(TicketResidue),
    Skipped(ResidueSkipped),
}

pub fn skipped_code(skipped: ResidueSkipped) -> &'static str {
    match skipped {
        ResidueSkipped::NoResidueProduct => "no_residue_product",
        ResidueSkipped::ResidueProductUnavailable => "residue_product_unavailable",
    }
}

pub fn parse_skipped(code: &str) -> Result<ResidueSkipped, DomainError> {
    match code {
        "no_residue_product" => Ok(ResidueSkipped::NoResidueProduct),
        "residue_product_unavailable" => Ok(ResidueSkipped::ResidueProductUnavailable),
        _ => Err(DomainError::Invalid {
            field: "residue_skipped",
            message: "Motivo do resíduo não lançado desconhecido.".to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_residue_weighs_more_than_zero() {
        assert!(TicketResidue::new(Uuid::nil(), Uuid::nil(), 0).is_err());
        let residue = TicketResidue::new(Uuid::nil(), Uuid::nil(), 600_500).unwrap();
        assert_eq!(residue.kg().to_string(), "600.5");
    }

    #[test]
    fn every_reason_reads_back_as_written() {
        for skipped in [
            ResidueSkipped::NoResidueProduct,
            ResidueSkipped::ResidueProductUnavailable,
        ] {
            assert_eq!(parse_skipped(skipped_code(skipped)).unwrap(), skipped);
        }
        assert!(parse_skipped("other").is_err());
    }
}

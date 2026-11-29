use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use shared_kernel::DomainError;
use shared_kernel::value_objects::capped_money;

use crate::enterprise::value_objects::money::{cents, round_div};
use crate::enterprise::value_objects::service_type::ServiceType;

pub const MOISTURE_ONLY_FOR_DRYING: &str = "Cobrança por ponto de umidade só vale para secagem.";

const GRAMS_PER_SACK: i128 = 60_000;
const GRAMS_PER_TONNE: i128 = 1_000_000;
const MILLI: i128 = 1_000;
const MAX_MOISTURE_SCALE: u32 = 3;

#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServicePricingKind {
    PerSack,
    PerTon,
    PerSackPerMoisturePoint,
}

text_enum!(ServicePricingKind, "pricing", "Modelo de cobrança inválido.", {
    PerSack => "per_sack",
    PerTon => "per_ton",
    PerSackPerMoisturePoint => "per_sack_per_moisture_point",
});

#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServicePricing {
    PerSack(i64),
    PerTon(i64),
    PerSackPerMoisturePoint { price: i64, base_moisture: Decimal },
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

pub fn check_moisture(field: &'static str, moisture: Decimal) -> Result<Decimal, DomainError> {
    if moisture < Decimal::ZERO || moisture > Decimal::ONE_HUNDRED {
        return Err(invalid(field, "A umidade deve ficar entre 0 e 100%."));
    }
    if moisture.normalize().scale() > MAX_MOISTURE_SCALE {
        return Err(invalid(
            field,
            "A umidade aceita no máximo 3 casas decimais.",
        ));
    }
    Ok(moisture.normalize())
}

impl ServicePricing {
    pub fn new(
        kind: ServicePricingKind,
        price: i64,
        base_moisture: Option<Decimal>,
    ) -> Result<Self, DomainError> {
        capped_money("price", price)?;
        if price <= 0 {
            return Err(invalid("price", "O preço deve ser maior que zero."));
        }
        match (kind, base_moisture) {
            (ServicePricingKind::PerSackPerMoisturePoint, Some(base)) => {
                Ok(ServicePricing::PerSackPerMoisturePoint {
                    price,
                    base_moisture: check_moisture("base_moisture", base)?,
                })
            }
            (ServicePricingKind::PerSackPerMoisturePoint, None) => Err(invalid(
                "base_moisture",
                "Informe a umidade base da secagem.",
            )),
            (_, Some(_)) => Err(invalid(
                "base_moisture",
                "A umidade base só vale para cobrança por ponto de umidade.",
            )),
            (ServicePricingKind::PerSack, None) => Ok(ServicePricing::PerSack(price)),
            (ServicePricingKind::PerTon, None) => Ok(ServicePricing::PerTon(price)),
        }
    }

    pub fn kind(&self) -> ServicePricingKind {
        match self {
            ServicePricing::PerSack(_) => ServicePricingKind::PerSack,
            ServicePricing::PerTon(_) => ServicePricingKind::PerTon,
            ServicePricing::PerSackPerMoisturePoint { .. } => {
                ServicePricingKind::PerSackPerMoisturePoint
            }
        }
    }

    pub fn price(&self) -> i64 {
        match self {
            ServicePricing::PerSack(price)
            | ServicePricing::PerTon(price)
            | ServicePricing::PerSackPerMoisturePoint { price, .. } => *price,
        }
    }

    pub fn base_moisture(&self) -> Option<Decimal> {
        match self {
            ServicePricing::PerSackPerMoisturePoint { base_moisture, .. } => Some(*base_moisture),
            _ => None,
        }
    }

    pub fn needs_moisture(&self) -> bool {
        matches!(self, ServicePricing::PerSackPerMoisturePoint { .. })
    }

    pub fn fits(&self, service_type: ServiceType) -> bool {
        !self.needs_moisture() || service_type == ServiceType::Drying
    }

    pub fn points_milli(&self, measured: Decimal) -> i128 {
        let Some(base) = self.base_moisture() else {
            return 0;
        };
        ((measured - base) * Decimal::from(MILLI))
            .trunc()
            .to_i128()
            .unwrap_or(0)
            .max(0)
    }

    pub fn value(&self, grams: i64, measured: Option<Decimal>) -> Result<i64, DomainError> {
        let weighed = i128::from(grams) * i128::from(self.price());
        let value = match self {
            ServicePricing::PerSack(_) => round_div(weighed, GRAMS_PER_SACK),
            ServicePricing::PerTon(_) => round_div(weighed, GRAMS_PER_TONNE),
            ServicePricing::PerSackPerMoisturePoint { .. } => {
                let points = self.points_milli(measured.unwrap_or_default());
                round_div(weighed * points, GRAMS_PER_SACK * MILLI)
            }
        };
        cents(value).map_err(|_| invalid("total", "O valor da medição é grande demais."))
    }
}

pub fn points_of(points_milli: i128) -> Decimal {
    Decimal::from_i128_with_scale(points_milli, 3).normalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(ServicePricingKind);

    fn decimal(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    fn field_of(result: Result<ServicePricing, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn the_price_is_required_above_zero_and_capped() {
        assert_eq!(
            field_of(ServicePricing::new(ServicePricingKind::PerSack, 0, None)),
            "price"
        );
        assert_eq!(
            field_of(ServicePricing::new(ServicePricingKind::PerTon, -1, None)),
            "price"
        );
        assert_eq!(
            field_of(ServicePricing::new(
                ServicePricingKind::PerSack,
                10_i64.pow(13) + 1,
                None
            )),
            "price"
        );
        assert!(ServicePricing::new(ServicePricingKind::PerSack, 150, None).is_ok());
    }

    #[test]
    fn the_base_moisture_belongs_only_to_the_moisture_point_and_stays_between_0_and_100() {
        let per_point = ServicePricingKind::PerSackPerMoisturePoint;

        assert_eq!(
            field_of(ServicePricing::new(per_point, 100, None)),
            "base_moisture"
        );
        assert_eq!(
            field_of(ServicePricing::new(
                ServicePricingKind::PerSack,
                100,
                Some(decimal("14"))
            )),
            "base_moisture"
        );
        assert_eq!(
            field_of(ServicePricing::new(per_point, 100, Some(decimal("100.5")))),
            "base_moisture"
        );
        assert_eq!(
            field_of(ServicePricing::new(per_point, 100, Some(decimal("-1")))),
            "base_moisture"
        );
        assert_eq!(
            field_of(ServicePricing::new(
                per_point,
                100,
                Some(decimal("14.1234"))
            )),
            "base_moisture"
        );
        assert_eq!(
            ServicePricing::new(per_point, 100, Some(decimal("14.125")))
                .unwrap()
                .base_moisture(),
            Some(decimal("14.125"))
        );
    }

    #[test]
    fn only_drying_takes_the_moisture_point() {
        let per_point = ServicePricing::new(
            ServicePricingKind::PerSackPerMoisturePoint,
            100,
            Some(decimal("14")),
        )
        .unwrap();
        let per_sack = ServicePricing::new(ServicePricingKind::PerSack, 100, None).unwrap();

        assert!(per_point.fits(ServiceType::Drying));
        assert!(!per_point.fits(ServiceType::Cleaning));
        assert!(per_sack.fits(ServiceType::Cleaning));
    }

    #[test]
    fn values_per_sack_and_per_tonne_round_half_up_to_the_cent() {
        let per_sack = ServicePricing::PerSack(150);
        let per_ton = ServicePricing::PerTon(2_500);

        assert_eq!(per_sack.value(60_000_000, None).unwrap(), 150_000);
        assert_eq!(per_sack.value(30_200, None).unwrap(), 76);
        assert_eq!(per_ton.value(30_000_000, None).unwrap(), 75_000);
        assert_eq!(per_ton.value(200, None).unwrap(), 1);
        assert_eq!(per_ton.value(199, None).unwrap(), 0);
    }

    #[test]
    fn eighteen_percent_over_fourteen_bills_four_points_per_sack() {
        let drying = ServicePricing::PerSackPerMoisturePoint {
            price: 100,
            base_moisture: decimal("14"),
        };

        assert_eq!(
            drying.value(60_000 * 300, Some(decimal("18"))).unwrap(),
            4 * 100 * 300
        );
        assert_eq!(drying.points_milli(decimal("18.5")), 4_500);
        assert_eq!(
            points_of(drying.points_milli(decimal("18.5"))),
            decimal("4.5")
        );
    }

    #[test]
    fn a_moisture_at_or_below_the_base_bills_nothing() {
        let drying = ServicePricing::PerSackPerMoisturePoint {
            price: 100,
            base_moisture: decimal("14"),
        };

        assert_eq!(drying.points_milli(decimal("13.2")), 0);
        assert_eq!(drying.value(60_000_000, Some(decimal("14"))).unwrap(), 0);
    }

    #[test]
    fn a_value_too_large_for_the_cents_is_invalid() {
        let per_sack = ServicePricing::PerSack(10_i64.pow(13));

        assert!(matches!(
            per_sack.value(i64::MAX, None),
            Err(DomainError::Invalid { field: "total", .. })
        ));
    }
}

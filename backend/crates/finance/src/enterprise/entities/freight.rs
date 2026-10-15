use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::freight_method::FreightMethod;
use crate::enterprise::value_objects::freight_terms::FreightTerms;
use crate::enterprise::value_objects::ticket_direction::TicketDirection;

const MEASURE_SCALE: u32 = 3;

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

pub fn company_pays(direction: TicketDirection, terms: FreightTerms) -> bool {
    matches!(
        (direction, terms),
        (TicketDirection::Outbound, FreightTerms::Cif)
            | (TicketDirection::Inbound, FreightTerms::Fob)
    )
}

pub fn measure_of_weight(net_weight_kg: i64) -> Decimal {
    Decimal::new(net_weight_kg, MEASURE_SCALE)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreightPayment {
    method: FreightMethod,
    rate: i64,
    measure: Option<Decimal>,
    value: i64,
    due_on: NaiveDate,
}

impl FreightPayment {
    pub fn new(
        method: FreightMethod,
        rate: i64,
        measure: Option<Decimal>,
        due_on: NaiveDate,
    ) -> Result<Self, DomainError> {
        if rate <= 0 {
            return Err(invalid("payment.rate", "A tarifa deve ser maior que zero."));
        }
        let (measure, value) = match (method, measure) {
            (FreightMethod::Fixed, None) => (None, rate),
            (FreightMethod::Fixed, Some(_)) => {
                return Err(invalid(
                    "payment.measure",
                    "Um frete de valor fechado não tem medida.",
                ));
            }
            (_, None) => return Err(invalid("payment.measure", "Informe a medida.")),
            (_, Some(measure)) => {
                let measure = measure.normalize();
                if measure <= Decimal::ZERO {
                    return Err(invalid(
                        "payment.measure",
                        "A medida deve ser maior que zero.",
                    ));
                }
                if measure.scale() > MEASURE_SCALE {
                    return Err(invalid(
                        "payment.measure",
                        "Use no máximo 3 casas decimais na medida.",
                    ));
                }
                if measure >= Decimal::new(1_000_000_000, 0) {
                    return Err(invalid("payment.measure", "Medida grande demais."));
                }
                let value = (Decimal::from(rate) * measure)
                    .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
                    .to_i64()
                    .ok_or_else(|| invalid("payment.rate", "Valor grande demais."))?;
                (Some(measure), value)
            }
        };
        if value <= 0 {
            return Err(invalid(
                "payment.rate",
                "O valor do frete deve ser maior que zero.",
            ));
        }
        Ok(Self {
            method,
            rate,
            measure,
            value,
            due_on,
        })
    }

    pub fn method(&self) -> FreightMethod {
        self.method
    }

    pub fn rate(&self) -> i64 {
        self.rate
    }

    pub fn measure(&self) -> Option<Decimal> {
        self.measure
    }

    pub fn value(&self) -> i64 {
        self.value
    }

    pub fn due_on(&self) -> NaiveDate {
        self.due_on
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Freight {
    id: Uuid,
    company_id: Uuid,
    ticket_id: Option<Uuid>,
    carrier_id: Uuid,
    terms: FreightTerms,
    company_pays: bool,
    payment: Option<FreightPayment>,
    informed_value: Option<i64>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct FreightTermsDraft {
    pub carrier_id: Uuid,
    pub terms: FreightTerms,
    pub company_pays: bool,
    pub payment: Option<FreightPayment>,
    pub informed_value: Option<i64>,
}

pub struct FreightRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub ticket_id: Option<Uuid>,
    pub carrier_id: Uuid,
    pub terms: FreightTerms,
    pub company_pays: bool,
    pub payment: Option<FreightPayment>,
    pub informed_value: Option<i64>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn check(draft: &FreightTermsDraft) -> Result<(), DomainError> {
    match (draft.company_pays, draft.payment.is_some()) {
        (true, false) => {
            return Err(invalid("payment", "Informe como a companhia paga o frete."));
        }
        (false, true) => {
            return Err(invalid(
                "payment",
                "Só há pagamento quando a companhia paga o frete.",
            ));
        }
        _ => {}
    }
    if draft.company_pays && draft.informed_value.is_some() {
        return Err(invalid(
            "informed_value",
            "O valor informado pelo transportador só vale quando a companhia não paga o frete.",
        ));
    }
    if draft.informed_value.is_some_and(|value| value < 0) {
        return Err(invalid(
            "informed_value",
            "O valor informado não pode ser negativo.",
        ));
    }
    Ok(())
}

impl Freight {
    pub fn new(
        company_id: Uuid,
        ticket_id: Option<Uuid>,
        draft: FreightTermsDraft,
    ) -> Result<Self, DomainError> {
        check(&draft)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            ticket_id,
            carrier_id: draft.carrier_id,
            terms: draft.terms,
            company_pays: draft.company_pays,
            payment: draft.payment,
            informed_value: draft.informed_value,
            version: 0,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: FreightRecord) -> Result<Self, DomainError> {
        let draft = FreightTermsDraft {
            carrier_id: record.carrier_id,
            terms: record.terms,
            company_pays: record.company_pays,
            payment: record.payment,
            informed_value: record.informed_value,
        };
        check(&draft)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            ticket_id: record.ticket_id,
            carrier_id: draft.carrier_id,
            terms: draft.terms,
            company_pays: draft.company_pays,
            payment: draft.payment,
            informed_value: draft.informed_value,
            version: record.version,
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

    pub fn ticket_id(&self) -> Option<Uuid> {
        self.ticket_id
    }

    pub fn carrier_id(&self) -> Uuid {
        self.carrier_id
    }

    pub fn terms(&self) -> FreightTerms {
        self.terms
    }

    pub fn company_pays(&self) -> bool {
        self.company_pays
    }

    pub fn payment(&self) -> Option<FreightPayment> {
        self.payment
    }

    pub fn informed_value(&self) -> Option<i64> {
        self.informed_value
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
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

    pub fn change(&mut self, draft: FreightTermsDraft) -> Result<(), DomainError> {
        check(&draft)?;
        self.carrier_id = draft.carrier_id;
        self.terms = draft.terms;
        self.company_pays = draft.company_pays;
        self.payment = draft.payment;
        self.informed_value = draft.informed_value;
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
    use std::str::FromStr;

    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn decimal(text: &str) -> Decimal {
        Decimal::from_str(text).unwrap()
    }

    #[test]
    fn who_pays_follows_the_ticket_direction_and_the_terms() {
        assert!(company_pays(TicketDirection::Outbound, FreightTerms::Cif));
        assert!(company_pays(TicketDirection::Inbound, FreightTerms::Fob));
        assert!(!company_pays(TicketDirection::Outbound, FreightTerms::Fob));
        assert!(!company_pays(TicketDirection::Inbound, FreightTerms::Cif));
    }

    #[test]
    fn the_value_is_the_rate_times_the_measure_rounded_half_up() {
        let per_km = FreightPayment::new(
            FreightMethod::PerKm,
            350,
            Some(decimal("120.5")),
            date("2026-04-10"),
        )
        .unwrap();
        let per_ton = FreightPayment::new(
            FreightMethod::PerTon,
            4_500,
            Some(measure_of_weight(32_450)),
            date("2026-04-10"),
        )
        .unwrap();
        let rounding = FreightPayment::new(
            FreightMethod::PerHour,
            1,
            Some(decimal("0.5")),
            date("2026-04-10"),
        )
        .unwrap();

        assert_eq!(per_km.value(), 42_175);
        assert_eq!(per_ton.measure(), Some(decimal("32.45")));
        assert_eq!(per_ton.value(), 146_025);
        assert_eq!(rounding.value(), 1);
    }

    #[test]
    fn a_fixed_freight_is_its_rate_and_has_no_measure() {
        let fixed =
            FreightPayment::new(FreightMethod::Fixed, 80_000, None, date("2026-04-10")).unwrap();

        assert_eq!(fixed.value(), 80_000);
        assert!(
            FreightPayment::new(
                FreightMethod::Fixed,
                80_000,
                Some(decimal("1")),
                date("2026-04-10")
            )
            .is_err()
        );
    }

    #[test]
    fn the_measure_is_positive_with_at_most_three_decimals() {
        for measure in [None, Some(decimal("0")), Some(decimal("1.0001"))] {
            assert!(matches!(
                FreightPayment::new(FreightMethod::PerKm, 1, measure, date("2026-04-10")),
                Err(DomainError::Invalid {
                    field: "payment.measure",
                    ..
                })
            ));
        }
        assert!(
            FreightPayment::new(
                FreightMethod::PerKm,
                0,
                Some(decimal("1")),
                date("2026-04-10")
            )
            .is_err()
        );
    }

    #[test]
    fn a_payment_exists_only_when_the_company_pays() {
        let payment =
            FreightPayment::new(FreightMethod::Fixed, 80_000, None, date("2026-04-10")).unwrap();
        let draft = |company_pays, payment, informed_value| FreightTermsDraft {
            carrier_id: Uuid::now_v7(),
            terms: FreightTerms::Cif,
            company_pays,
            payment,
            informed_value,
        };

        assert!(Freight::new(Uuid::now_v7(), None, draft(true, Some(payment), None)).is_ok());
        assert!(Freight::new(Uuid::now_v7(), None, draft(false, None, Some(50_000))).is_ok());
        for (company_pays, payment, informed_value, field) in [
            (true, None, None, "payment"),
            (false, Some(payment), None, "payment"),
            (true, Some(payment), Some(1), "informed_value"),
            (false, None, Some(-1), "informed_value"),
        ] {
            match Freight::new(
                Uuid::now_v7(),
                None,
                draft(company_pays, payment, informed_value),
            ) {
                Err(DomainError::Invalid { field: got, .. }) => assert_eq!(got, field),
                other => panic!("expected invalid {field}, got {other:?}"),
            }
        }
    }
}

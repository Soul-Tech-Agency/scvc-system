use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::{Decimal, RoundingStrategy};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{non_negative, positive};
use crate::enterprise::value_objects::money::MAX_AMOUNT;
use crate::enterprise::value_objects::{FreightMethod, FreightTerms};

const MEASURE_LIMIT: i64 = 1_000_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FreightPayment {
    method: FreightMethod,
    rate: i64,
    measure: Option<Decimal>,
    value: i64,
    due_on: NaiveDate,
}

pub(crate) fn checked_measure(measure: Decimal) -> Result<Decimal, DomainError> {
    let normalized = measure.normalize();
    if normalized.scale() > 3 {
        return Err(DomainError::invalid(
            "measure",
            "Use no máximo 3 casas decimais.",
        ));
    }
    if normalized <= Decimal::ZERO || normalized >= Decimal::from(MEASURE_LIMIT) {
        return Err(DomainError::invalid(
            "measure",
            "A medida precisa ser maior que zero e menor que 1.000.000.000.",
        ));
    }
    Ok(normalized)
}

impl FreightPayment {
    pub(crate) fn new(
        method: FreightMethod,
        rate: i64,
        measure: Option<Decimal>,
        due_on: NaiveDate,
    ) -> Result<Self, DomainError> {
        let rate = positive("rate", rate)?;
        let (measure, value) = match (method, measure) {
            (FreightMethod::Fixed, None) => (None, rate),
            (FreightMethod::Fixed, Some(_)) => {
                return Err(DomainError::invalid(
                    "measure",
                    "O frete fixo não tem medida.",
                ));
            }
            (_, None) => {
                return Err(DomainError::invalid(
                    "measure",
                    "Informe a medida do frete.",
                ));
            }
            (_, Some(measure)) => {
                let measure = checked_measure(measure)?;
                let value = Decimal::from(rate)
                    .checked_mul(measure)
                    .map(|v| v.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero))
                    .and_then(|v| i64::try_from(v).ok())
                    .filter(|v| *v <= MAX_AMOUNT)
                    .ok_or_else(|| DomainError::invalid("measure", "Valor grande demais."))?;
                (Some(measure), value)
            }
        };
        if value <= 0 {
            return Err(DomainError::invalid(
                "rate",
                "O valor do frete precisa ser maior que zero.",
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

    pub(crate) fn restore(
        method: FreightMethod,
        rate: i64,
        measure: Option<Decimal>,
        value: i64,
        due_on: NaiveDate,
    ) -> Result<Self, DomainError> {
        let mut payment = Self::new(method, rate, measure, due_on)?;
        payment.value = positive("value", value)?;
        Ok(payment)
    }

    pub(crate) fn method(&self) -> FreightMethod {
        self.method
    }

    pub(crate) fn rate(&self) -> i64 {
        self.rate
    }

    pub(crate) fn measure(&self) -> Option<Decimal> {
        self.measure
    }

    pub(crate) fn value(&self) -> i64 {
        self.value
    }

    pub(crate) fn due_on(&self) -> NaiveDate {
        self.due_on
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FreightDraft {
    pub(crate) ticket_id: Option<Uuid>,
    pub(crate) carrier_id: Uuid,
    pub(crate) terms: FreightTerms,
    pub(crate) company_pays: bool,
    pub(crate) payment: Option<FreightPayment>,
    pub(crate) informed_value: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Freight {
    id: Uuid,
    company_id: Uuid,
    draft: FreightDraft,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

fn validated(draft: FreightDraft) -> Result<FreightDraft, DomainError> {
    if draft.company_pays != draft.payment.is_some() {
        return Err(DomainError::invalid(
            "payment",
            "Informe o pagamento só quando a empresa paga o frete.",
        ));
    }
    if draft.company_pays && draft.informed_value.is_some() {
        return Err(DomainError::invalid(
            "informed_value",
            "O valor informado só vale quando a empresa não paga o frete.",
        ));
    }
    if let Some(value) = draft.informed_value {
        non_negative("informed_value", value)?;
    }
    Ok(draft)
}

impl Freight {
    pub(crate) fn new(
        company_id: Uuid,
        draft: FreightDraft,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Self::restore(Uuid::now_v7(), company_id, draft, 0, now, None)
    }

    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        draft: FreightDraft,
        version: i64,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id,
            company_id,
            draft: validated(draft)?,
            version,
            created_at,
            deleted_at,
        })
    }

    pub(crate) fn update(&mut self, draft: FreightDraft) -> Result<(), DomainError> {
        let draft = validated(FreightDraft {
            ticket_id: self.draft.ticket_id,
            ..draft
        })?;
        self.draft = draft;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn draft(&self) -> &FreightDraft {
        &self.draft
    }

    pub(crate) fn remove(&mut self, now: DateTime<Utc>) {
        self.deleted_at = Some(now);
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn ticket_id(&self) -> Option<Uuid> {
        self.draft.ticket_id
    }

    pub(crate) fn carrier_id(&self) -> Uuid {
        self.draft.carrier_id
    }

    pub(crate) fn terms(&self) -> FreightTerms {
        self.draft.terms
    }

    pub(crate) fn company_pays(&self) -> bool {
        self.draft.company_pays
    }

    pub(crate) fn payment(&self) -> Option<&FreightPayment> {
        self.draft.payment.as_ref()
    }

    pub(crate) fn informed_value(&self) -> Option<i64> {
        self.draft.informed_value
    }

    #[cfg(test)]
    pub(crate) fn stored(&self) -> Self {
        Self {
            version: self.version + 1,
            ..self.clone()
        }
    }

    pub(crate) fn version(&self) -> i64 {
        self.version
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;
    use crate::enterprise::entities::tests::date;

    fn decimal(value: &str) -> Decimal {
        Decimal::from_str(value).unwrap()
    }

    #[test]
    fn values_rate_times_measure_rounded_half_up() {
        let due = date("2026-03-20");
        let per_km =
            FreightPayment::new(FreightMethod::PerKm, 350, Some(decimal("120.5")), due).unwrap();
        assert_eq!(per_km.value(), 42_175);
        let half =
            FreightPayment::new(FreightMethod::PerTon, 1, Some(decimal("2.5")), due).unwrap();
        assert_eq!(half.value(), 3);
        let fixed = FreightPayment::new(FreightMethod::Fixed, 90_000, None, due).unwrap();
        assert_eq!(fixed.value(), 90_000);
    }

    #[test]
    fn checks_the_measure_against_its_column() {
        let due = date("2026-03-20");
        let field = |r: Result<FreightPayment, DomainError>| match r {
            Err(DomainError::Invalid { field, .. }) => Some(field),
            _ => None,
        };
        assert_eq!(
            field(FreightPayment::new(
                FreightMethod::PerKm,
                1,
                Some(decimal("1.0001")),
                due
            )),
            Some("measure")
        );
        assert!(FreightPayment::new(FreightMethod::PerKm, 1, Some(decimal("1.5000")), due).is_ok());
        assert_eq!(
            field(FreightPayment::new(
                FreightMethod::PerKm,
                1,
                Some(decimal("1000000000")),
                due
            )),
            Some("measure")
        );
        assert_eq!(
            field(FreightPayment::new(FreightMethod::PerKm, 1, None, due)),
            Some("measure")
        );
        assert_eq!(
            field(FreightPayment::new(
                FreightMethod::Fixed,
                1,
                Some(decimal("1")),
                due
            )),
            Some("measure")
        );
        assert_eq!(
            field(FreightPayment::new(
                FreightMethod::PerHour,
                i64::MAX / 2,
                Some(decimal("999999999.999")),
                due
            )),
            Some("rate")
        );
        assert_eq!(
            field(FreightPayment::new(
                FreightMethod::PerKm,
                1,
                Some(decimal("0.001")),
                due
            )),
            Some("rate")
        );
    }

    #[test]
    fn a_payment_only_when_the_company_pays() {
        let payment = FreightPayment::new(FreightMethod::Fixed, 100, None, date("2026-03-20")).ok();
        let draft = |company_pays, payment: Option<FreightPayment>, informed_value| FreightDraft {
            ticket_id: None,
            carrier_id: Uuid::now_v7(),
            terms: FreightTerms::Cif,
            company_pays,
            payment,
            informed_value,
        };
        assert!(
            Freight::new(
                Uuid::now_v7(),
                draft(true, payment.clone(), None),
                Utc::now()
            )
            .is_ok()
        );
        assert!(Freight::new(Uuid::now_v7(), draft(true, None, None), Utc::now()).is_err());
        assert!(Freight::new(Uuid::now_v7(), draft(false, payment, None), Utc::now()).is_err());
        assert!(Freight::new(Uuid::now_v7(), draft(false, None, Some(500)), Utc::now()).is_ok());
    }
}

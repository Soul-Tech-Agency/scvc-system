use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::contract::PaymentTerms;
use crate::enterprise::value_objects::billing_basis::BillingBasis;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::service_pricing::{MOISTURE_ONLY_FOR_DRYING, ServicePricing};
use crate::enterprise::value_objects::service_type::ServiceType;
use crate::enterprise::value_objects::text::NOTES;

pub const LABEL: &str = "Contrato de prestação de serviço";

pub const CLOSED: &str = "Este contrato de serviço está encerrado e não aceita novos tickets nem medições. Reabra o contrato para cobrar de novo.";
pub const OPEN: &str = "Este contrato de serviço já está aberto.";
pub const WAIVER_DATE_MISSING: &str = "Informe até quando a taxa de retirada fica isenta.";
pub const WAIVER_DATE_WITHOUT_WAIVER: &str =
    "A data de isenção só vale com a isenção da taxa de retirada ligada.";
pub const WAIVER_BEFORE_PERIOD: &str =
    "A isenção não pode terminar antes do início do período do serviço.";
pub const WAIVER_TOO_LATE: &str = "A isenção pode valer até 1 ano depois do fim do período.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceLine {
    service_type: ServiceType,
    pricing: ServicePricing,
}

impl ServiceLine {
    pub fn new(service_type: ServiceType, pricing: ServicePricing) -> Self {
        Self {
            service_type,
            pricing,
        }
    }

    pub fn service_type(&self) -> ServiceType {
        self.service_type
    }

    pub fn pricing(&self) -> ServicePricing {
        self.pricing
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceContractTerms<'a> {
    pub partner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    pub estimated_quantity: Option<i64>,
    pub billing_basis: BillingBasis,
    pub payment: PaymentTerms,
    pub delivery_from: NaiveDate,
    pub delivery_until: NaiveDate,
    pub waiver_until: Option<NaiveDate>,
    pub notes: Option<&'a str>,
    pub lines: Vec<ServiceLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceContract {
    id: Uuid,
    company_id: Uuid,
    number: ContractNumber,
    partner_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    estimated_quantity: Option<i64>,
    billing_basis: BillingBasis,
    payment: PaymentTerms,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    waiver_until: Option<NaiveDate>,
    notes: Option<String>,
    lines: Vec<ServiceLine>,
    closed_at: Option<DateTime<Utc>>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct ServiceContractRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub number: String,
    pub partner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    pub estimated_quantity: Option<i64>,
    pub billing_basis: BillingBasis,
    pub payment_modality: PaymentModality,
    pub payment_term_days: Option<i32>,
    pub payment_due_on: Option<NaiveDate>,
    pub delivery_from: NaiveDate,
    pub delivery_until: NaiveDate,
    pub waiver_until: Option<NaiveDate>,
    pub notes: Option<String>,
    pub lines: Vec<ServiceLine>,
    pub closed_at: Option<DateTime<Utc>>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

pub fn line_field(index: usize, field: &str) -> &'static str {
    match (index, field) {
        (0, "service_type") => "lines[0].service_type",
        (0, "pricing") => "lines[0].pricing",
        (0, "price") => "lines[0].price",
        (0, "base_moisture") => "lines[0].base_moisture",
        (1, "service_type") => "lines[1].service_type",
        (1, "pricing") => "lines[1].pricing",
        (1, "price") => "lines[1].price",
        (1, "base_moisture") => "lines[1].base_moisture",
        _ => "lines",
    }
}

pub fn service_payment(
    modality: PaymentModality,
    term_days: Option<i32>,
    due_on: Option<NaiveDate>,
) -> Result<PaymentTerms, DomainError> {
    if modality == PaymentModality::OnFixation {
        return Err(invalid(
            "payment_modality",
            "Contrato de serviço não tem pagamento por fixação.",
        ));
    }
    PaymentTerms::new(modality, term_days, due_on, Pricing::Fixed(1))
}

pub fn waiver(waives: bool, until: Option<NaiveDate>) -> Result<Option<NaiveDate>, DomainError> {
    match (waives, until) {
        (true, None) => Err(invalid("waives_withdrawal_fee_until", WAIVER_DATE_MISSING)),
        (false, Some(_)) => Err(invalid(
            "waives_withdrawal_fee_until",
            WAIVER_DATE_WITHOUT_WAIVER,
        )),
        (true, until) => Ok(until),
        (false, None) => Ok(None),
    }
}

pub fn closed_rule(field: &'static str) -> shared_kernel::UseCaseError {
    shared_kernel::UseCaseError::FieldRule {
        code: "service_contract_closed",
        field,
        message: CLOSED.to_string(),
    }
}

fn check_lines(lines: &[ServiceLine]) -> Result<(), DomainError> {
    if lines.is_empty() {
        return Err(invalid("lines", "Informe ao menos um serviço."));
    }
    for (index, line) in lines.iter().enumerate() {
        if lines[..index]
            .iter()
            .any(|earlier| earlier.service_type == line.service_type)
        {
            return Err(invalid(
                line_field(index, "service_type"),
                "Cada serviço aparece uma vez só no contrato.",
            ));
        }
        if !line.pricing.fits(line.service_type) {
            return Err(invalid(
                line_field(index, "pricing"),
                MOISTURE_ONLY_FOR_DRYING,
            ));
        }
    }
    Ok(())
}

pub const WAIVER_WINDOW_DAYS: u64 = 30;

pub fn latest_waiver(delivery_until: NaiveDate) -> Option<NaiveDate> {
    delivery_until.checked_add_months(Months::new(12))
}

struct Checked {
    notes: Option<String>,
}

fn check(terms: &ServiceContractTerms<'_>) -> Result<Checked, DomainError> {
    if terms.delivery_until < terms.delivery_from {
        return Err(invalid(
            "delivery_until",
            "O fim do período não pode ser antes do início.",
        ));
    }
    if terms
        .estimated_quantity
        .is_some_and(|quantity| quantity <= 0)
    {
        return Err(invalid(
            "estimated_quantity",
            "A quantidade estimada deve ser maior que zero.",
        ));
    }
    if terms
        .waiver_until
        .is_some_and(|until| until < terms.delivery_from)
    {
        return Err(invalid("waives_withdrawal_fee_until", WAIVER_BEFORE_PERIOD));
    }
    if terms
        .waiver_until
        .is_some_and(|until| Some(until) > latest_waiver(terms.delivery_until))
    {
        return Err(invalid("waives_withdrawal_fee_until", WAIVER_TOO_LATE));
    }
    check_lines(&terms.lines)?;
    Ok(Checked {
        notes: NOTES.optional(terms.notes)?,
    })
}

impl ServiceContract {
    pub fn new(
        company_id: Uuid,
        number: ContractNumber,
        terms: ServiceContractTerms<'_>,
    ) -> Result<Self, DomainError> {
        let checked = check(&terms)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            number,
            partner_id: terms.partner_id,
            product_id: terms.product_id,
            harvest_id: terms.harvest_id,
            estimated_quantity: terms.estimated_quantity,
            billing_basis: terms.billing_basis,
            payment: terms.payment,
            delivery_from: terms.delivery_from,
            delivery_until: terms.delivery_until,
            waiver_until: terms.waiver_until,
            notes: checked.notes,
            lines: terms.lines,
            closed_at: None,
            version: 0,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: ServiceContractRecord) -> Result<Self, DomainError> {
        let payment = service_payment(
            record.payment_modality,
            record.payment_term_days,
            record.payment_due_on,
        )?;
        let terms = ServiceContractTerms {
            partner_id: record.partner_id,
            product_id: record.product_id,
            harvest_id: record.harvest_id,
            estimated_quantity: record.estimated_quantity,
            billing_basis: record.billing_basis,
            payment,
            delivery_from: record.delivery_from,
            delivery_until: record.delivery_until,
            waiver_until: record.waiver_until,
            notes: record.notes.as_deref(),
            lines: record.lines.clone(),
        };
        let checked = check(&terms)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            number: ContractNumber::new(&record.number)?,
            partner_id: record.partner_id,
            product_id: record.product_id,
            harvest_id: record.harvest_id,
            estimated_quantity: record.estimated_quantity,
            billing_basis: record.billing_basis,
            payment,
            delivery_from: record.delivery_from,
            delivery_until: record.delivery_until,
            waiver_until: record.waiver_until,
            notes: checked.notes,
            lines: record.lines,
            closed_at: record.closed_at,
            version: record.version,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    #[cfg(test)]
    pub fn terms(&self) -> ServiceContractTerms<'_> {
        ServiceContractTerms {
            partner_id: self.partner_id,
            product_id: self.product_id,
            harvest_id: self.harvest_id,
            estimated_quantity: self.estimated_quantity,
            billing_basis: self.billing_basis,
            payment: self.payment,
            delivery_from: self.delivery_from,
            delivery_until: self.delivery_until,
            waiver_until: self.waiver_until,
            notes: self.notes.as_deref(),
            lines: self.lines.clone(),
        }
    }

    pub fn amend(&mut self, terms: ServiceContractTerms<'_>) -> Result<(), DomainError> {
        let checked = check(&terms)?;
        self.partner_id = terms.partner_id;
        self.product_id = terms.product_id;
        self.harvest_id = terms.harvest_id;
        self.estimated_quantity = terms.estimated_quantity;
        self.billing_basis = terms.billing_basis;
        self.payment = terms.payment;
        self.delivery_from = terms.delivery_from;
        self.delivery_until = terms.delivery_until;
        self.waiver_until = terms.waiver_until;
        self.notes = checked.notes;
        self.lines = terms.lines;
        Ok(())
    }

    pub fn changed_fields(&self, other: &ServiceContract) -> Vec<&'static str> {
        let mut fields = Vec::new();
        let mut differs = |field: &'static str, changed: bool| {
            if changed {
                fields.push(field);
            }
        };
        differs("number", self.number != other.number);
        differs("partner_id", self.partner_id != other.partner_id);
        differs("product_id", self.product_id != other.product_id);
        differs("harvest_id", self.harvest_id != other.harvest_id);
        differs(
            "estimated_quantity",
            self.estimated_quantity != other.estimated_quantity,
        );
        differs("billing_basis", self.billing_basis != other.billing_basis);
        differs(
            "payment_modality",
            self.payment.modality() != other.payment.modality(),
        );
        differs(
            "payment_term_days",
            self.payment.term_days() != other.payment.term_days(),
        );
        differs(
            "payment_due_on",
            self.payment.due_on() != other.payment.due_on(),
        );
        differs("delivery_from", self.delivery_from != other.delivery_from);
        differs(
            "delivery_until",
            self.delivery_until != other.delivery_until,
        );
        differs(
            "waives_withdrawal_fee",
            self.waiver_until.is_some() != other.waiver_until.is_some(),
        );
        differs(
            "waives_withdrawal_fee_until",
            self.waiver_until != other.waiver_until,
        );
        differs("notes", self.notes != other.notes);
        differs("lines", self.lines != other.lines);
        fields
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn number(&self) -> &ContractNumber {
        &self.number
    }

    pub fn partner_id(&self) -> Uuid {
        self.partner_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn harvest_id(&self) -> Uuid {
        self.harvest_id
    }

    pub fn estimated_quantity(&self) -> Option<i64> {
        self.estimated_quantity
    }

    pub fn billing_basis(&self) -> BillingBasis {
        self.billing_basis
    }

    pub fn payment(&self) -> PaymentTerms {
        self.payment
    }

    pub fn delivery_from(&self) -> NaiveDate {
        self.delivery_from
    }

    pub fn delivery_until(&self) -> NaiveDate {
        self.delivery_until
    }

    pub fn waives_withdrawal_fee(&self) -> bool {
        self.waiver_until.is_some()
    }

    pub fn waiver_until(&self) -> Option<NaiveDate> {
        self.waiver_until
    }

    #[cfg(test)]
    pub fn waiver_window_until(&self) -> NaiveDate {
        self.delivery_until + chrono::Days::new(WAIVER_WINDOW_DAYS)
    }

    #[cfg(test)]
    pub fn waives_on(&self, date: NaiveDate) -> bool {
        self.deleted_at.is_none()
            && self.delivery_from <= date
            && date <= self.waiver_window_until()
    }

    pub fn notes(&self) -> Option<&str> {
        self.notes.as_deref()
    }

    pub fn lines(&self) -> &[ServiceLine] {
        &self.lines
    }

    pub fn closed_at(&self) -> Option<DateTime<Utc>> {
        self.closed_at
    }

    pub fn is_open(&self) -> bool {
        self.closed_at.is_none()
    }

    pub fn status(&self) -> &'static str {
        if self.is_open() { "open" } else { "closed" }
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

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn registered_year(&self) -> i32 {
        date_of(self.created_at).year()
    }

    pub fn set_number(&mut self, number: ContractNumber) {
        self.number = number;
    }

    pub fn close(&mut self) {
        if self.closed_at.is_none() {
            self.closed_at = Some(Utc::now());
        }
    }

    pub fn reopen(&mut self) -> Result<(), DomainError> {
        if self.closed_at.is_none() {
            return Err(DomainError::Rule {
                code: "service_contract_open",
                message: OPEN.to_string(),
            });
        }
        self.closed_at = None;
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
    use rust_decimal::Decimal;

    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn cleaning() -> ServiceLine {
        ServiceLine::new(ServiceType::Cleaning, ServicePricing::PerSack(150))
    }

    fn drying() -> ServiceLine {
        ServiceLine::new(
            ServiceType::Drying,
            ServicePricing::PerSackPerMoisturePoint {
                price: 100,
                base_moisture: Decimal::from(14),
            },
        )
    }

    fn terms<'a>() -> ServiceContractTerms<'a> {
        ServiceContractTerms {
            partner_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            harvest_id: Uuid::now_v7(),
            estimated_quantity: Some(60_000_000),
            billing_basis: BillingBasis::NetBeforeDiscounts,
            payment: service_payment(PaymentModality::Term, Some(30), None).unwrap(),
            delivery_from: date("2026-11-01"),
            delivery_until: date("2026-11-30"),
            waiver_until: None,
            notes: Some("  Porto  "),
            lines: vec![cleaning(), drying()],
        }
    }

    fn number() -> ContractNumber {
        ContractNumber::new("001/2026").unwrap()
    }

    fn field_of<T: std::fmt::Debug>(result: Result<T, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn a_new_contract_is_open_at_version_zero_with_trimmed_notes_and_no_waiver() {
        let contract = ServiceContract::new(Uuid::now_v7(), number(), terms()).unwrap();

        assert!(contract.is_open());
        assert_eq!(contract.status(), "open");
        assert_eq!(contract.version(), 0);
        assert_eq!(contract.notes(), Some("Porto"));
        assert!(!contract.waives_withdrawal_fee());
    }

    #[test]
    fn a_service_contract_never_pays_on_fixation() {
        assert_eq!(
            field_of(service_payment(PaymentModality::OnFixation, Some(0), None)),
            "payment_modality"
        );
        assert_eq!(
            field_of(service_payment(PaymentModality::Term, None, None)),
            "payment_term_days"
        );
        assert_eq!(
            field_of(service_payment(PaymentModality::OnDelivery, Some(5), None)),
            "payment_term_days"
        );
    }

    #[test]
    fn the_period_the_estimate_and_the_lines_are_checked() {
        let company = Uuid::now_v7();
        let mut reversed = terms();
        reversed.delivery_until = date("2026-10-31");
        let mut zero = terms();
        zero.estimated_quantity = Some(0);
        let mut empty = terms();
        empty.lines = Vec::new();
        let mut twice = terms();
        twice.lines = vec![cleaning(), cleaning()];
        let mut cleaning_by_point = terms();
        cleaning_by_point.lines = vec![ServiceLine::new(ServiceType::Cleaning, drying().pricing())];

        assert_eq!(
            field_of(ServiceContract::new(company, number(), reversed)),
            "delivery_until"
        );
        assert_eq!(
            field_of(ServiceContract::new(company, number(), zero)),
            "estimated_quantity"
        );
        assert_eq!(
            field_of(ServiceContract::new(company, number(), empty)),
            "lines"
        );
        assert_eq!(
            field_of(ServiceContract::new(company, number(), twice)),
            "lines[1].service_type"
        );
        assert_eq!(
            field_of(ServiceContract::new(company, number(), cleaning_by_point)),
            "lines[0].pricing"
        );
    }

    #[test]
    fn the_waiver_date_is_set_only_with_the_waiver_and_not_before_the_period() {
        assert_eq!(field_of(waiver(true, None)), "waives_withdrawal_fee_until");
        assert_eq!(
            field_of(waiver(false, Some(date("2026-12-20")))),
            "waives_withdrawal_fee_until"
        );
        assert_eq!(waiver(false, None).unwrap(), None);
        let mut early = terms();
        early.waiver_until = Some(date("2026-10-31"));
        assert_eq!(
            field_of(ServiceContract::new(Uuid::now_v7(), number(), early)),
            "waives_withdrawal_fee_until"
        );
        let mut after_the_period = terms();
        after_the_period.waiver_until = Some(date("2026-12-20"));
        assert!(ServiceContract::new(Uuid::now_v7(), number(), after_the_period).is_ok());
    }

    #[test]
    fn the_waiver_ends_at_most_one_year_after_the_period() {
        let mut last_day = terms();
        last_day.waiver_until = Some(date("2027-11-30"));
        let mut one_day_more = terms();
        one_day_more.waiver_until = Some(date("2027-12-01"));
        let mut leap = terms();
        leap.delivery_from = date("2028-02-01");
        leap.delivery_until = date("2028-02-29");
        leap.waiver_until = Some(date("2029-03-01"));

        assert!(ServiceContract::new(Uuid::now_v7(), number(), last_day).is_ok());
        assert_eq!(
            field_of(ServiceContract::new(Uuid::now_v7(), number(), one_day_more)),
            "waives_withdrawal_fee_until"
        );
        assert_eq!(
            field_of(ServiceContract::new(Uuid::now_v7(), number(), leap)),
            "waives_withdrawal_fee_until"
        );
        assert_eq!(latest_waiver(date("2028-02-29")), Some(date("2029-02-28")));
    }

    #[test]
    fn the_waiver_window_runs_to_thirty_days_after_the_period_open_or_closed() {
        let mut contract = ServiceContract::new(Uuid::now_v7(), number(), terms()).unwrap();
        contract.close();

        assert_eq!(contract.waiver_window_until(), date("2026-12-30"));
        assert!(!contract.waives_on(date("2026-10-31")));
        assert!(contract.waives_on(date("2026-11-01")));
        assert!(contract.waives_on(date("2026-12-30")));
        assert!(!contract.waives_on(date("2026-12-31")));
        contract.remove();
        assert!(!contract.waives_on(date("2026-12-15")));
    }

    #[test]
    fn changing_the_period_end_keeps_the_waiver_date() {
        let mut waived = terms();
        waived.waiver_until = Some(date("2026-11-30"));
        let mut contract = ServiceContract::new(Uuid::now_v7(), number(), waived).unwrap();
        let mut moved = contract.terms().clone();
        moved.delivery_until = date("2026-12-31");
        let moved = ServiceContractTerms {
            notes: None,
            ..moved
        };

        contract.amend(moved).unwrap();

        assert_eq!(contract.waiver_until(), Some(date("2026-11-30")));
    }

    #[test]
    fn the_changed_fields_name_what_differs() {
        let contract = ServiceContract::new(Uuid::now_v7(), number(), terms()).unwrap();
        let mut other = contract.clone();
        let mut amended = contract.terms().clone();
        amended.delivery_until = date("2026-12-31");
        amended.lines = vec![cleaning()];
        let amended = ServiceContractTerms {
            notes: Some("Porto"),
            ..amended
        };
        other.amend(amended).unwrap();
        other.set_number(ContractNumber::new("CT-9").unwrap());

        assert_eq!(
            contract.changed_fields(&other),
            ["number", "delivery_until", "lines"]
        );
    }

    #[test]
    fn reopening_needs_a_closed_contract_and_removal_is_stamped_once() {
        let mut contract = ServiceContract::new(Uuid::now_v7(), number(), terms()).unwrap();

        assert!(matches!(
            contract.reopen(),
            Err(DomainError::Rule {
                code: "service_contract_open",
                ..
            })
        ));
        contract.close();
        let closed_at = contract.closed_at();
        contract.close();
        assert_eq!(contract.closed_at(), closed_at);
        contract.reopen().unwrap();
        assert!(contract.is_open());
        contract.remove();
        let removed_at = contract.deleted_at();
        contract.remove();
        assert_eq!(contract.deleted_at(), removed_at);
    }
}

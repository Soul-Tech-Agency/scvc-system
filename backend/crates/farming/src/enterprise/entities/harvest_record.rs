use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::field::Field;
use crate::enterprise::entities::planting::Planting;
use crate::enterprise::value_objects::text::{NOTES, TICKET_CODE};

/// A ticket of the linked grain merchant, in another company, as it was when a person chose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedTicket {
    pub company_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub weighed_on: NaiveDate,
    pub net_grams: i64,
    pub final_grams: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvestRecord {
    id: Uuid,
    company_id: Uuid,
    planting_id: Uuid,
    harvested_on: NaiveDate,
    net_grams: i64,
    final_grams: i64,
    destination_id: Option<Uuid>,
    ticket_code: Option<String>,
    ticket: Option<LinkedTicket>,
    notes: Option<String>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct StoredHarvestRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub planting_id: Uuid,
    pub harvested_on: NaiveDate,
    pub net_grams: i64,
    pub final_grams: i64,
    pub destination_id: Option<Uuid>,
    pub ticket_code: Option<String>,
    pub ticket: Option<LinkedTicket>,
    pub notes: Option<String>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

pub struct NewHarvestRecord<'a> {
    pub planting: &'a Planting,
    pub field: &'a Field,
    pub today: NaiveDate,
    pub harvested_on: NaiveDate,
    pub net_grams: i64,
    pub final_grams: i64,
    pub destination_id: Option<Uuid>,
    pub ticket_code: Option<&'a str>,
    pub notes: Option<&'a str>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn harvested_on(today: NaiveDate, harvested_on: NaiveDate) -> Result<NaiveDate, DomainError> {
    if harvested_on > today {
        return Err(invalid("harvested_on", "A data não pode ser no futuro."));
    }
    Ok(harvested_on)
}

const MAX_NET_GRAMS: i64 = 100_000_000;
const CONFIRM_FROM_NET_GRAMS: i64 = 60_000_000;

fn capped_weights(net_grams: i64, final_grams: i64) -> Result<(i64, i64), DomainError> {
    if net_grams > MAX_NET_GRAMS {
        return Err(invalid(
            "net_grams",
            "O peso não pode passar de 100 toneladas.",
        ));
    }
    weights(net_grams, final_grams)
}

fn weights(net_grams: i64, final_grams: i64) -> Result<(i64, i64), DomainError> {
    const MISSING: &str = "Informe o peso.";
    if net_grams <= 0 {
        return Err(invalid("net_grams", MISSING));
    }
    if final_grams <= 0 {
        return Err(invalid("final_grams", MISSING));
    }
    if final_grams > net_grams {
        return Err(invalid(
            "final_grams",
            "O peso final não pode passar do peso líquido.",
        ));
    }
    Ok((net_grams, final_grams))
}

impl HarvestRecord {
    pub fn new(new: NewHarvestRecord<'_>) -> Result<Self, DomainError> {
        if new.field.is_removed() {
            return Err(Field::removed_error());
        }
        let (net_grams, final_grams) = capped_weights(new.net_grams, new.final_grams)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: new.planting.company_id(),
            planting_id: new.planting.id(),
            harvested_on: harvested_on(new.today, new.harvested_on)?,
            net_grams,
            final_grams,
            destination_id: new.destination_id,
            ticket_code: TICKET_CODE.optional(new.ticket_code)?,
            ticket: None,
            notes: NOTES.optional(new.notes)?,
            version: 0,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(stored: StoredHarvestRecord) -> Result<Self, DomainError> {
        let (net_grams, final_grams) = weights(stored.net_grams, stored.final_grams)?;
        Ok(Self {
            id: stored.id,
            company_id: stored.company_id,
            planting_id: stored.planting_id,
            harvested_on: stored.harvested_on,
            net_grams,
            final_grams,
            destination_id: stored.destination_id,
            ticket_code: stored.ticket_code,
            ticket: stored.ticket,
            notes: stored.notes,
            version: stored.version,
            created_at: stored.created_at,
            deleted_at: stored.deleted_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn planting_id(&self) -> Uuid {
        self.planting_id
    }

    pub fn harvested_on(&self) -> NaiveDate {
        self.harvested_on
    }

    pub fn net_grams(&self) -> i64 {
        self.net_grams
    }

    pub fn final_grams(&self) -> i64 {
        self.final_grams
    }

    pub fn destination_id(&self) -> Option<Uuid> {
        self.destination_id
    }

    pub fn ticket_code(&self) -> Option<&str> {
        self.ticket_code.as_deref()
    }

    pub fn ticket(&self) -> Option<&LinkedTicket> {
        self.ticket.as_ref()
    }

    pub fn notes(&self) -> Option<&str> {
        self.notes.as_deref()
    }

    pub fn version(&self) -> i64 {
        self.version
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

    /// From 60 t of peso líquido, inclusive, the person saving it confirms the weight.
    pub fn needs_weight_confirmation(&self) -> bool {
        self.net_grams >= CONFIRM_FROM_NET_GRAMS
    }

    pub fn change_harvested_on(
        &mut self,
        today: NaiveDate,
        date: NaiveDate,
    ) -> Result<(), DomainError> {
        self.harvested_on = harvested_on(today, date)?;
        Ok(())
    }

    /// The 100 t limit holds for a new peso líquido: a heavier one saved before it stays editable.
    pub fn change_weights(&mut self, net_grams: i64, final_grams: i64) -> Result<(), DomainError> {
        let check = if net_grams == self.net_grams {
            weights
        } else {
            capped_weights
        };
        (self.net_grams, self.final_grams) = check(net_grams, final_grams)?;
        Ok(())
    }

    pub fn change_destination(&mut self, destination_id: Option<Uuid>) {
        self.destination_id = destination_id;
    }

    pub fn change_ticket_code(&mut self, ticket_code: Option<&str>) -> Result<(), DomainError> {
        self.ticket_code = TICKET_CODE.optional(ticket_code)?;
        Ok(())
    }

    /// The colheita keeps its own date, code and weights: a load may be split between talhões.
    pub fn link_ticket(&mut self, ticket: Option<LinkedTicket>) {
        self.ticket = ticket;
    }

    pub fn change_notes(&mut self, notes: Option<&str>) -> Result<(), DomainError> {
        self.notes = NOTES.optional(notes)?;
        Ok(())
    }

    pub fn remove(&mut self, at: DateTime<Utc>) {
        self.deleted_at.get_or_insert(at);
    }

    #[cfg(test)]
    pub fn bump_version(&mut self) {
        self.version += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::planting::NewPlanting;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn field() -> Field {
        Field::new(Uuid::now_v7(), None, "Talhão A", 2_420_000).unwrap()
    }

    fn planting(field: &Field) -> Planting {
        Planting::new(NewPlanting {
            field,
            harvest_id: Uuid::now_v7(),
            planted_area_m2: None,
            planted_on: None,
            cultivar: None,
        })
        .unwrap()
    }

    fn new<'a>(planting: &'a Planting, field: &'a Field) -> NewHarvestRecord<'a> {
        NewHarvestRecord {
            planting,
            field,
            today: date("2026-03-10"),
            harvested_on: date("2026-03-10"),
            net_grams: 30_000_000,
            final_grams: 28_500_000,
            destination_id: None,
            ticket_code: Some(" T-123 "),
            notes: None,
        }
    }

    fn invalid_of(result: Result<HarvestRecord, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn a_load_keeps_its_plantio_weights_and_trimmed_ticket_code() {
        let field = field();
        let planting = planting(&field);

        let record = HarvestRecord::new(new(&planting, &field)).unwrap();

        assert_eq!(record.planting_id(), planting.id());
        assert_eq!(record.company_id(), planting.company_id());
        assert_eq!(record.net_grams(), 30_000_000);
        assert_eq!(record.final_grams(), 28_500_000);
        assert_eq!(record.ticket_code(), Some("T-123"));
    }

    #[test]
    fn a_weight_of_zero_a_final_above_the_net_or_a_future_date_is_invalid() {
        let field = field();
        let planting = planting(&field);

        assert_eq!(
            invalid_of(HarvestRecord::new(NewHarvestRecord {
                net_grams: 0,
                ..new(&planting, &field)
            })),
            ("net_grams", "Informe o peso.".to_string())
        );
        assert_eq!(
            invalid_of(HarvestRecord::new(NewHarvestRecord {
                final_grams: -1,
                ..new(&planting, &field)
            })),
            ("final_grams", "Informe o peso.".to_string())
        );
        assert_eq!(
            invalid_of(HarvestRecord::new(NewHarvestRecord {
                final_grams: 30_000_001,
                ..new(&planting, &field)
            })),
            (
                "final_grams",
                "O peso final não pode passar do peso líquido.".to_string()
            )
        );
        assert_eq!(
            invalid_of(HarvestRecord::new(NewHarvestRecord {
                harvested_on: date("2026-03-11"),
                ..new(&planting, &field)
            })),
            ("harvested_on", "A data não pode ser no futuro.".to_string())
        );
    }

    #[test]
    fn the_weight_needs_a_confirmation_from_exactly_60_tonnes() {
        let field = field();
        let planting = planting(&field);
        let with = |net_grams| {
            HarvestRecord::new(NewHarvestRecord {
                net_grams,
                ..new(&planting, &field)
            })
            .unwrap()
        };

        assert!(!with(59_999_999).needs_weight_confirmation());
        assert!(with(60_000_000).needs_weight_confirmation());
    }

    #[test]
    fn a_net_weight_saved_above_the_limit_stays_editable_but_takes_no_other_above_it() {
        let field = field();
        let planting = planting(&field);
        let mut record = HarvestRecord::new(new(&planting, &field)).unwrap();
        record.net_grams = 110_000_000;

        record.change_weights(110_000_000, 104_000_000).unwrap();

        assert_eq!(record.final_grams(), 104_000_000);
        assert!(record.change_weights(105_000_000, 104_000_000).is_err());
        assert_eq!(record.net_grams(), 110_000_000);
    }

    #[test]
    fn a_removed_field_takes_no_colheita() {
        let mut field = field();
        let planting = planting(&field);
        field.remove(Utc::now());

        assert!(matches!(
            HarvestRecord::new(new(&planting, &field)),
            Err(DomainError::Rule {
                code: "field_removed",
                ..
            })
        ));
    }

    #[test]
    fn a_change_of_the_weights_keeps_the_final_within_the_net() {
        let field = field();
        let planting = planting(&field);
        let mut record = HarvestRecord::new(new(&planting, &field)).unwrap();

        assert!(record.change_weights(10, 11).is_err());
        record.change_weights(20, 20).unwrap();

        assert_eq!((record.net_grams(), record.final_grams()), (20, 20));
    }

    #[test]
    fn a_colheita_weighs_at_most_100_tonnes_on_register_and_on_update() {
        let field = field();
        let planting = planting(&field);
        let message = "O peso não pode passar de 100 toneladas.".to_string();

        let mut record = HarvestRecord::new(NewHarvestRecord {
            net_grams: 100_000_000,
            final_grams: 100_000_000,
            ..new(&planting, &field)
        })
        .unwrap();
        let refused = HarvestRecord::new(NewHarvestRecord {
            net_grams: 100_000_001,
            final_grams: 100_000_000,
            ..new(&planting, &field)
        });

        assert_eq!(invalid_of(refused), ("net_grams", message));
        assert!(record.change_weights(100_000_001, 100_000_000).is_err());
        assert_eq!(record.net_grams(), 100_000_000);
        record.change_weights(100_000_000, 99_999_999).unwrap();
    }
}

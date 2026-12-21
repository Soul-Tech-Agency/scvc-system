use chrono::{DateTime, Utc};
use shared_kernel::value_objects::PartnerType;

use crate::enterprise::entities::ticket::{Discount, Participant, TicketProduct};
pub use crate::enterprise::value_objects::correction_source::CorrectionSource;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::plate::Plate;

pub const SCALE_TRANSPORT_REASON: &str = "Transporte completado pela balança";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    Text(String),
    Kilograms(i32),
    Moment(DateTime<Utc>),
    Direction(Direction),
    Flag(bool),
    Plate(Option<Plate>),
    Plates(Vec<Plate>),
    Product(Option<TicketProduct>),
    Participant(Option<Participant>),
    Discounts(Vec<Discount>),
}

impl FieldValue {
    pub fn same_as(&self, other: &FieldValue) -> bool {
        match (self, other) {
            (FieldValue::Participant(left), FieldValue::Participant(right)) => {
                left.as_ref().map(Participant::alias_id)
                    == right.as_ref().map(Participant::alias_id)
            }
            (left, right) => left == right,
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            FieldValue::Plate(plate) => plate.is_none(),
            FieldValue::Plates(plates) => plates.is_empty(),
            FieldValue::Product(product) => product.is_none(),
            FieldValue::Participant(participant) => participant.is_none(),
            FieldValue::Discounts(discounts) => discounts.is_empty(),
            FieldValue::Text(text) => text.is_empty(),
            FieldValue::Kilograms(_)
            | FieldValue::Moment(_)
            | FieldValue::Direction(_)
            | FieldValue::Flag(_) => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldChange {
    pub field: String,
    pub before: FieldValue,
    pub after: FieldValue,
}

impl FieldChange {
    pub fn new(field: &str, before: FieldValue, after: FieldValue) -> Self {
        Self {
            field: field.to_string(),
            before,
            after,
        }
    }

    pub fn same_as(&self, other: &FieldChange) -> bool {
        self.field == other.field
            && self.before.same_as(&other.before)
            && self.after.same_as(&other.after)
    }

    pub fn participant_type(&self) -> Option<PartnerType> {
        let name = self.field.strip_prefix("participants.")?;
        name.parse::<PartnerType>().ok()
    }

    pub fn is_transport(&self) -> bool {
        matches!(self.field.as_str(), "tractor_plate" | "trailer_plates")
            || matches!(
                self.participant_type(),
                Some(PartnerType::Driver | PartnerType::Carrier)
            )
    }
}

pub fn source_of_resend(changes: &[FieldChange]) -> CorrectionSource {
    let fill_in = !changes.is_empty()
        && changes
            .iter()
            .all(|change| change.is_transport() && change.before.is_empty());
    if fill_in {
        CorrectionSource::ScaleTransport
    } else {
        CorrectionSource::Scale
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn plate(text: &str) -> FieldValue {
        FieldValue::Plate(Plate::parse("tractor_plate", text).unwrap())
    }

    fn driver(name: &str) -> FieldValue {
        FieldValue::Participant(Some(
            Participant::new(PartnerType::Driver, Some(name), Uuid::now_v7()).unwrap(),
        ))
    }

    #[test]
    fn a_resend_that_only_fills_empty_transport_fields_is_a_transport_fill_in() {
        let changes = vec![
            FieldChange::new(
                "participants.driver",
                FieldValue::Participant(None),
                driver("Motorista"),
            ),
            FieldChange::new("tractor_plate", FieldValue::Plate(None), plate("ABC1D23")),
        ];

        assert_eq!(source_of_resend(&changes), CorrectionSource::ScaleTransport);
    }

    #[test]
    fn replacing_a_transport_value_or_changing_another_field_is_a_scale_correction() {
        let replaced = vec![FieldChange::new(
            "tractor_plate",
            plate("ABC1D23"),
            plate("ABC1D24"),
        )];
        let mixed = vec![
            FieldChange::new("tractor_plate", FieldValue::Plate(None), plate("ABC1D24")),
            FieldChange::new(
                "gross_weight_kg",
                FieldValue::Kilograms(30_000),
                FieldValue::Kilograms(30_100),
            ),
        ];

        assert_eq!(source_of_resend(&replaced), CorrectionSource::Scale);
        assert_eq!(source_of_resend(&mixed), CorrectionSource::Scale);
    }
}

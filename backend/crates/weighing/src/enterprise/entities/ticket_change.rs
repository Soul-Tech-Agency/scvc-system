use chrono::{DateTime, Utc};
use shared_kernel::value_objects::PartnerType;

use crate::enterprise::entities::ticket::{Discount, Participant, TicketProduct, moves_stock};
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

    /// The scale says the same again, even under another name.
    pub fn repeats(&self, other: &FieldValue) -> bool {
        let measures = |discount: &Discount| {
            (
                discount.alias_id(),
                discount.weight_grams(),
                discount.measured_value(),
                discount.discount_percentage(),
            )
        };
        match (self, other) {
            (FieldValue::Product(left), FieldValue::Product(right)) => {
                left.as_ref().map(TicketProduct::alias_id)
                    == right.as_ref().map(TicketProduct::alias_id)
            }
            (FieldValue::Discounts(left), FieldValue::Discounts(right)) => {
                left.iter().map(measures).eq(right.iter().map(measures))
            }
            (left, right) => left.same_as(right),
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

    pub fn is_driver_or_carrier(&self) -> bool {
        matches!(
            self.participant_type(),
            Some(PartnerType::Driver | PartnerType::Carrier)
        )
    }

    pub fn is_transport(&self) -> bool {
        matches!(self.field.as_str(), "tractor_plate" | "trailer_plates")
            || self.is_driver_or_carrier()
    }

    /// The field never moves the stock, so a resend writes it without asking a person.
    pub fn enters_without_asking(&self) -> bool {
        match self.participant_type() {
            Some(partner_type) => !moves_stock(partner_type),
            None => matches!(
                self.field.as_str(),
                "scale_code" | "first_weighing_at" | "tractor_plate" | "trailer_plates"
            ),
        }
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
    use crate::enterprise::value_objects::discount_values::DiscountWeight;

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
    fn the_same_product_and_discounts_under_other_names_repeat_and_another_weight_does_not() {
        let (soybean, moisture) = (Uuid::now_v7(), Uuid::now_v7());
        let product =
            |name| FieldValue::Product(Some(TicketProduct::new(Some(name), soybean).unwrap()));
        let discounts = |name, grams| {
            let weight = DiscountWeight::from_grams(grams).unwrap();
            FieldValue::Discounts(vec![
                Discount::new(Some(name), moisture, None, None, weight).unwrap(),
            ])
        };

        assert!(product("SOJA").repeats(&product("SOJA GRAO")));
        assert!(!product("SOJA").repeats(&FieldValue::Product(None)));
        assert!(discounts("Umidade", 540_000).repeats(&discounts("UMID", 540_000)));
        assert!(!discounts("Umidade", 540_000).repeats(&discounts("Umidade", 540_500)));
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

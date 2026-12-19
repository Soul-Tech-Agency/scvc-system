use std::str::FromStr;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::ticket::{Discount, Participant, TicketProduct};
use crate::enterprise::entities::ticket_change::{FieldChange, FieldValue};
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::discount_values::DiscountWeight;
use crate::enterprise::value_objects::plate::Plate;

fn corrupt() -> DomainError {
    DomainError::Invalid {
        field: "changes",
        message: "Histórico de alteração inválido.".to_string(),
    }
}

pub fn value_json(value: &FieldValue) -> Value {
    match value {
        FieldValue::Text(text) => json!(text),
        FieldValue::Kilograms(kg) => json!(kg.to_string()),
        FieldValue::Moment(at) => json!(at),
        FieldValue::Direction(direction) => json!(direction.as_str()),
        FieldValue::Flag(flag) => json!(flag),
        FieldValue::Plate(plate) => json!(plate.as_ref().map(Plate::as_str)),
        FieldValue::Plates(plates) => json!(plates.iter().map(Plate::as_str).collect::<Vec<_>>()),
        FieldValue::Product(product) => json!(product.as_ref().map(|product| json!({
            "alias_id": product.alias_id(),
            "name": product.name(),
        }))),
        FieldValue::Participant(participant) => json!(
            participant
                .as_ref()
                .map(|participant| json!({ "alias_id": participant.alias_id() }))
        ),
        FieldValue::Discounts(discounts) => json!(
            discounts
                .iter()
                .map(|discount| json!({
                    "alias_id": discount.alias_id(),
                    "name": discount.name(),
                    "measured_value": discount.measured_value().map(|value| value.to_string()),
                    "discount_percentage": discount
                        .discount_percentage()
                        .map(|value| value.to_string()),
                    "weight_kg": discount.weight_kg().to_string(),
                }))
                .collect::<Vec<_>>()
        ),
    }
}

pub fn changes_json(changes: &[FieldChange]) -> Value {
    Value::Array(
        changes
            .iter()
            .map(|change| {
                json!({
                    "field": change.field,
                    "before": value_json(&change.before),
                    "after": value_json(&change.after),
                })
            })
            .collect(),
    )
}

fn uuid(value: &Value) -> Result<Uuid, DomainError> {
    value
        .as_str()
        .and_then(|text| Uuid::parse_str(text).ok())
        .ok_or_else(corrupt)
}

fn decimal(value: &Value) -> Result<Option<Decimal>, DomainError> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) => Decimal::from_str(text).map(Some).map_err(|_| corrupt()),
        _ => Err(corrupt()),
    }
}

fn plate(value: &Value) -> Result<Option<Plate>, DomainError> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) => Plate::parse("changes", text),
        _ => Err(corrupt()),
    }
}

fn value_from(field: &str, value: &Value) -> Result<FieldValue, DomainError> {
    let text = || value.as_str().ok_or_else(corrupt);
    Ok(match field {
        "scale_code" | "source_document" => FieldValue::Text(text()?.to_string()),
        "tare_weight_kg" | "gross_weight_kg" => {
            FieldValue::Kilograms(text()?.parse::<i32>().map_err(|_| corrupt())?)
        }
        "first_weighing_at" | "second_weighing_at" => {
            FieldValue::Moment(text()?.parse::<DateTime<Utc>>().map_err(|_| corrupt())?)
        }
        "direction" => FieldValue::Direction(text()?.parse::<Direction>()?),
        "third_party" => FieldValue::Flag(value.as_bool().ok_or_else(corrupt)?),
        "tractor_plate" => FieldValue::Plate(plate(value)?),
        "trailer_plates" => FieldValue::Plates(
            value
                .as_array()
                .ok_or_else(corrupt)?
                .iter()
                .map(|item| plate(item)?.ok_or_else(corrupt))
                .collect::<Result<_, _>>()?,
        ),
        "product" => FieldValue::Product(match value {
            Value::Null => None,
            product => Some(TicketProduct::new(
                product["name"].as_str(),
                uuid(&product["alias_id"])?,
            )?),
        }),
        "discounts" => FieldValue::Discounts(
            value
                .as_array()
                .ok_or_else(corrupt)?
                .iter()
                .map(|discount| {
                    let weight = decimal(&discount["weight_kg"])?.ok_or_else(corrupt)?;
                    Discount::new(
                        discount["name"].as_str(),
                        uuid(&discount["alias_id"])?,
                        decimal(&discount["measured_value"])?,
                        decimal(&discount["discount_percentage"])?,
                        DiscountWeight::from_kg(weight, "changes")?,
                    )
                })
                .collect::<Result<_, _>>()?,
        ),
        participant => {
            let partner_type = participant
                .strip_prefix("participants.")
                .ok_or_else(corrupt)?
                .parse()?;
            FieldValue::Participant(match value {
                Value::Null => None,
                participant => Some(Participant::new(
                    partner_type,
                    None,
                    uuid(&participant["alias_id"])?,
                )?),
            })
        }
    })
}

pub fn changes_from_json(value: &Value) -> Result<Vec<FieldChange>, DomainError> {
    value
        .as_array()
        .ok_or_else(corrupt)?
        .iter()
        .map(|change| {
            let field = change["field"].as_str().ok_or_else(corrupt)?;
            Ok(FieldChange::new(
                field,
                value_from(field, &change["before"])?,
                value_from(field, &change["after"])?,
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::PartnerType;

    use super::*;

    #[test]
    fn every_kind_of_field_reads_back_as_written_without_participant_names() {
        let alias_id = Uuid::now_v7();
        let discount = Discount::new(
            Some("Umidade"),
            Uuid::now_v7(),
            Some(Decimal::new(180, 1)),
            Some(Decimal::new(30, 1)),
            DiscountWeight::from_grams(1_020_500).unwrap(),
        )
        .unwrap();
        let changes = vec![
            FieldChange::new(
                "scale_code",
                FieldValue::Text("1".into()),
                FieldValue::Text("2".into()),
            ),
            FieldChange::new(
                "gross_weight_kg",
                FieldValue::Kilograms(34_300),
                FieldValue::Kilograms(34_180),
            ),
            FieldChange::new(
                "second_weighing_at",
                FieldValue::Moment("2026-12-01T12:00:00Z".parse().unwrap()),
                FieldValue::Moment("2026-12-01T13:00:00Z".parse().unwrap()),
            ),
            FieldChange::new(
                "direction",
                FieldValue::Direction(Direction::Inbound),
                FieldValue::Direction(Direction::Outbound),
            ),
            FieldChange::new(
                "third_party",
                FieldValue::Flag(false),
                FieldValue::Flag(true),
            ),
            FieldChange::new(
                "tractor_plate",
                FieldValue::Plate(None),
                FieldValue::Plate(Plate::parse("p", "ABC1D23").unwrap()),
            ),
            FieldChange::new(
                "trailer_plates",
                FieldValue::Plates(Vec::new()),
                FieldValue::Plates(vec![Plate::parse("p", "XYZ9A88").unwrap().unwrap()]),
            ),
            FieldChange::new(
                "product",
                FieldValue::Product(None),
                FieldValue::Product(Some(TicketProduct::new(Some("SOJA"), alias_id).unwrap())),
            ),
            FieldChange::new(
                "participants.driver",
                FieldValue::Participant(None),
                FieldValue::Participant(Some(
                    Participant::new(PartnerType::Driver, None, alias_id).unwrap(),
                )),
            ),
            FieldChange::new(
                "discounts",
                FieldValue::Discounts(Vec::new()),
                FieldValue::Discounts(vec![discount]),
            ),
        ];

        let json = changes_json(&changes);

        assert_eq!(changes_from_json(&json).unwrap(), changes);
    }

    #[test]
    fn a_participant_is_stored_without_its_name() {
        let alias_id = Uuid::now_v7();
        let changes = vec![FieldChange::new(
            "participants.producer",
            FieldValue::Participant(None),
            FieldValue::Participant(Some(
                Participant::new(PartnerType::Producer, Some("Produtor Exemplo"), alias_id)
                    .unwrap(),
            )),
        )];

        let json = changes_json(&changes);

        assert!(!json.to_string().contains("Produtor Exemplo"));
        assert!(changes_from_json(&json).is_ok());
    }

    #[test]
    fn a_change_of_an_unknown_shape_is_refused() {
        assert!(changes_from_json(&json!({})).is_err());
        assert!(
            changes_from_json(&json!([{ "field": "gross_weight_kg", "before": 1, "after": "2" }]))
                .is_err()
        );
    }
}

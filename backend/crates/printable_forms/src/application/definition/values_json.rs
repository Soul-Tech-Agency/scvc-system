use std::collections::BTreeMap;
use std::str::FromStr;

use rust_decimal::Decimal;
use serde_json::{Map, Value, json};
use shared_kernel::PathMessage;

use crate::enterprise::services::document_validation::INVALID_VALUE;
use crate::enterprise::services::free_values::{FreeValueInput, normalize_line_feeds};
use crate::enterprise::value_objects::document_values::{DocumentValues, FreeValue};

pub fn free_value_inputs(
    value: &Value,
) -> Result<BTreeMap<String, FreeValueInput>, Vec<PathMessage>> {
    match value {
        Value::Null => Ok(BTreeMap::new()),
        Value::Object(entries) => Ok(entries
            .iter()
            .map(|(key, entry)| {
                let input = match entry {
                    Value::Null => FreeValueInput::Null,
                    Value::String(text) => FreeValueInput::Text(text.clone()),
                    Value::Number(number) => number
                        .as_i64()
                        .map_or(FreeValueInput::Other, FreeValueInput::Integer),
                    _ => FreeValueInput::Other,
                };
                (key.clone(), input)
            })
            .collect()),
        _ => Err(vec![PathMessage::new("free_values", INVALID_VALUE)]),
    }
}

fn free_value_json(value: &FreeValue) -> Value {
    match value {
        FreeValue::Text(text) => json!(text),
        FreeValue::Number(number) => json!(number.normalize().to_string()),
        FreeValue::Money(cents) => json!(cents),
        FreeValue::Date(date) => json!(date.format("%Y-%m-%d").to_string()),
    }
}

pub fn document_values_json(values: &DocumentValues) -> Value {
    let variables: Map<String, Value> = values
        .variables
        .iter()
        .map(|(key, variable)| {
            (
                key.as_str().to_string(),
                json!({ "group": variable.group, "label": variable.label, "text": variable.text }),
            )
        })
        .collect();
    let free_fields: Map<String, Value> = values
        .free_fields
        .iter()
        .map(|(id, field)| {
            (
                id.as_str().to_string(),
                json!({
                    "label": field.label,
                    "type": field.field_type.as_str(),
                    "value": field.value.as_ref().map(free_value_json),
                    "text": field.text,
                }),
            )
        })
        .collect();
    json!({
        "record": values.record.as_ref().map(|record| json!({
            "source": record.source.as_str(),
            "id": record.id,
            "label": record.label,
        })),
        "today": values.today.format("%Y-%m-%d").to_string(),
        "variables": variables,
        "free_fields": free_fields,
    })
}

/// Whether an issued document's snapshot was made from these free values, compared as the issue
/// stores them: `1.50` is `1.5`, and a blank text is no value.
pub fn holds_free_values(snapshot: &Value, sent: &Value) -> bool {
    let empty = Map::new();
    let stored = snapshot["free_fields"].as_object().unwrap_or(&empty);
    let sent = sent.as_object().unwrap_or(&empty);
    stored.keys().chain(sent.keys()).all(|id| {
        let field = stored.get(id).unwrap_or(&Value::Null);
        let value = sent.get(id).map_or(Value::Null, |value| {
            stored_value(value, field["type"] == "number")
        });
        field["value"] == value
    })
}

fn stored_value(sent: &Value, is_number: bool) -> Value {
    let Value::String(text) = sent else {
        return sent.clone();
    };
    if is_number && let Ok(number) = Decimal::from_str(text) {
        return json!(number.normalize().to_string());
    }
    let text = normalize_line_feeds(text);
    if text.trim().is_empty() {
        Value::Null
    } else {
        json!(text)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use uuid::Uuid;

    use super::*;
    use crate::enterprise::services::fixtures::day;
    use crate::enterprise::value_objects::document_definition::{
        DataSource, FreeFieldId, FreeFieldTypeKey,
    };
    use crate::enterprise::value_objects::document_values::{
        FrozenFreeField, RecordRef, ResolvedVariable,
    };
    use crate::enterprise::value_objects::variable_key::VariableKey;

    #[test]
    fn reads_free_values_by_their_json_type() {
        let inputs = free_value_inputs(&json!({
            "f_a": "Soja", "f_b": 11850, "f_c": null, "f_d": 1.5, "f_e": true
        }))
        .unwrap();
        assert_eq!(inputs["f_a"], FreeValueInput::Text("Soja".to_string()));
        assert_eq!(inputs["f_b"], FreeValueInput::Integer(11_850));
        assert_eq!(inputs["f_c"], FreeValueInput::Null);
        assert_eq!(inputs["f_d"], FreeValueInput::Other);
        assert_eq!(inputs["f_e"], FreeValueInput::Other);
        assert!(free_value_inputs(&Value::Null).unwrap().is_empty());
        assert_eq!(
            free_value_inputs(&json!([])).unwrap_err(),
            [PathMessage::new("free_values", INVALID_VALUE)]
        );
    }

    #[test]
    fn knows_the_free_values_a_stored_snapshot_was_made_from() {
        let snapshot = json!({ "free_fields": {
            "f_text": { "label": "Produto", "type": "long_text", "value": "Soja\nseca", "text": "Soja\nseca" },
            "f_number": { "label": "Sacas", "type": "number", "value": "350.5", "text": "350,5" },
            "f_money": { "label": "Preço", "type": "money", "value": 11850, "text": "R$ 118,50" },
            "f_empty": { "label": "Obs.", "type": "short_text", "value": null, "text": null }
        }});
        let same = json!({ "f_text": "Soja\r\nseca", "f_number": "350.50", "f_money": 11850, "f_empty": " " });
        assert!(holds_free_values(&snapshot, &same));
        for (id, value) in [
            ("f_text", json!("Soja")),
            ("f_number", json!("350.51")),
            ("f_money", json!(11851)),
            ("f_money", Value::Null),
            ("f_empty", json!("a")),
            ("f_other", json!("a")),
        ] {
            let mut other = same.clone();
            other[id] = value;
            assert!(!holds_free_values(&snapshot, &other), "{id}");
        }
        let mut without_the_empty = same.clone();
        without_the_empty.as_object_mut().unwrap().remove("f_empty");
        assert!(holds_free_values(&snapshot, &without_the_empty));
        assert!(!holds_free_values(&snapshot, &Value::Null));
        assert!(holds_free_values(
            &json!({ "free_fields": {} }),
            &Value::Null
        ));
    }

    #[test]
    fn writes_the_snapshot_in_the_stored_shape() {
        let id = |value: &str| FreeFieldId::parse(value).unwrap();
        let field = |label: &str, field_type, value: Option<FreeValue>, text: Option<&str>| {
            FrozenFreeField {
                label: label.to_string(),
                field_type,
                value,
                text: text.map(str::to_string),
            }
        };
        let values = DocumentValues {
            record: Some(RecordRef {
                source: DataSource::PurchaseContract,
                id: Uuid::nil(),
                label: "Contrato 004/2026 · João da Silva".to_string(),
            }),
            today: day(2026, 12, 21),
            variables: BTreeMap::from([
                (
                    VariableKey::PartnerName,
                    ResolvedVariable {
                        group: "Vendedor".to_string(),
                        label: "Nome".to_string(),
                        text: Some("João da Silva".to_string()),
                    },
                ),
                (
                    VariableKey::PartnerStateRegistration,
                    ResolvedVariable {
                        group: "Vendedor".to_string(),
                        label: "Inscrição estadual".to_string(),
                        text: None,
                    },
                ),
                (
                    VariableKey::ContractPremiumPerSack,
                    ResolvedVariable {
                        group: "Contrato".to_string(),
                        label: "Adicional por saca".to_string(),
                        text: Some(String::new()),
                    },
                ),
            ]),
            free_fields: BTreeMap::from([
                (
                    id("f_localent"),
                    field(
                        "Local",
                        FreeFieldTypeKey::ShortText,
                        Some(FreeValue::Text("Armazém 2".to_string())),
                        Some("Armazém 2"),
                    ),
                ),
                (
                    id("f_qtdsacas"),
                    field(
                        "Qtd",
                        FreeFieldTypeKey::Number,
                        Some(FreeValue::Number(Decimal::new(3_5050, 2))),
                        Some("350,5"),
                    ),
                ),
                (
                    id("f_precosca"),
                    field(
                        "Preço",
                        FreeFieldTypeKey::Money,
                        Some(FreeValue::Money(11_850)),
                        Some("R$ 118,50"),
                    ),
                ),
                (
                    id("f_dataentr"),
                    field(
                        "Entrega",
                        FreeFieldTypeKey::Date,
                        Some(FreeValue::Date(day(2026, 12, 22))),
                        Some("22/12/2026"),
                    ),
                ),
                (
                    id("f_observac"),
                    field("Obs", FreeFieldTypeKey::LongText, None, None),
                ),
            ]),
        };
        assert_eq!(
            document_values_json(&values),
            json!({
                "record": { "source": "purchase_contract", "id": "00000000-0000-0000-0000-000000000000",
                            "label": "Contrato 004/2026 · João da Silva" },
                "today": "2026-12-21",
                "variables": {
                    "partner.name": { "group": "Vendedor", "label": "Nome", "text": "João da Silva" },
                    "partner.state_registration": { "group": "Vendedor", "label": "Inscrição estadual", "text": null },
                    "contract.premium_per_sack": { "group": "Contrato", "label": "Adicional por saca", "text": "" }
                },
                "free_fields": {
                    "f_localent": { "label": "Local", "type": "short_text", "value": "Armazém 2", "text": "Armazém 2" },
                    "f_qtdsacas": { "label": "Qtd", "type": "number", "value": "350.5", "text": "350,5" },
                    "f_precosca": { "label": "Preço", "type": "money", "value": 11850, "text": "R$ 118,50" },
                    "f_dataentr": { "label": "Entrega", "type": "date", "value": "2026-12-22", "text": "22/12/2026" },
                    "f_observac": { "label": "Obs", "type": "long_text", "value": null, "text": null }
                }
            })
        );
    }

    #[test]
    fn a_document_without_record_stores_a_null_record() {
        let values = DocumentValues {
            record: None,
            today: day(2027, 1, 1),
            variables: BTreeMap::new(),
            free_fields: BTreeMap::new(),
        };
        assert_eq!(
            document_values_json(&values),
            json!({ "record": null, "today": "2027-01-01", "variables": {}, "free_fields": {} })
        );
    }
}

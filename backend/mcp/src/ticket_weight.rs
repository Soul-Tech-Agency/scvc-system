//! The gross weight of a corrected ticket (`crates/weighing/docs/corrections.md`): the model's
//! `weight_confirmed` is always dropped, and set only beside the warning the preview shows.

use serde_json::Value;

use crate::enrichers::{Enriched, kilograms};

pub const UPDATE: &str = "weighing_ticket_update";
const FLAG: &str = "weight_confirmed";
const CONFIRM_FROM_KG: i64 = 60_000;
const MAX_KG: i64 = 100_000;

pub fn corrected(before: Option<&Value>, body: &Value) -> Enriched {
    let mut sent = body.clone();
    if let Some(fields) = sent.as_object_mut() {
        fields.remove(FLAG);
    }
    let changed = body["gross_weight_kg"].as_i64().filter(|kg| {
        (CONFIRM_FROM_KG..=MAX_KG).contains(kg)
            && before.and_then(|ticket| ticket["gross_weight_kg"].as_i64()) != Some(*kg)
    });
    let mut lines = Vec::new();
    if let Some(kg) = changed {
        sent[FLAG] = Value::Bool(true);
        lines.push(format!(
            "Confirme o peso bruto: é de 60.000 kg ou mais. O ticket fica com {}.",
            kilograms(kg * 1000)
        ));
    }
    Enriched {
        lines,
        body: Some(sent),
        ..Enriched::default()
    }
}

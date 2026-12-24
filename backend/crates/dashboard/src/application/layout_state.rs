use serde_json::{Map, Value, json};

use crate::enterprise::entities::card::{Card, Layout, NUMBER, Slot};
use crate::enterprise::value_objects::formula::{Formula, HarvestChoice, MetricLeaf};

pub fn layout_state(layout: &Layout) -> Value {
    let cards: Vec<Value> = layout
        .slots()
        .iter()
        .map(|slot| match slot {
            Slot::Readable(card) => card_state(card),
            Slot::Unsupported(card) => card.stored().clone(),
        })
        .collect();
    json!({ "cards": cards })
}

/// The JSON pointers of what a member wrote in a layout: each title, and each label of the
/// series of a card this build may not read.
pub fn personal_fields(state: &Value) -> Vec<String> {
    let mut fields = Vec::new();
    for (index, card) in items(state, "cards").iter().enumerate() {
        fields.push(format!("/cards/{index}/title"));
        let series = items(card, "series").len();
        fields.extend((0..series).map(|at| format!("/cards/{index}/series/{at}/label")));
    }
    fields
}

fn items<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value
        .get(name)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn card_state(card: &Card) -> Value {
    json!({
        "id": card.id(),
        "kind": NUMBER,
        "title": card.title(),
        "width": card.width(),
        "format": card.format().as_str(),
        "formula": formula_state(card.formula()),
    })
}

pub fn formula_state(formula: &Formula) -> Value {
    match formula {
        Formula::Metric(leaf) => metric_state(leaf),
        Formula::Constant(constant) => json!({ "const": constant.text() }),
        Formula::Operation { operator, args } => json!({
            "op": operator.as_str(),
            "args": args.iter().map(formula_state).collect::<Vec<_>>(),
        }),
    }
}

fn metric_state(leaf: &MetricLeaf) -> Value {
    let given = leaf.params();
    let mut params = Map::new();
    let mut put = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            params.insert(name.to_string(), value);
        }
    };
    put("account_id", given.account_id.map(|id| json!(id)));
    put("due_until", given.due_until.map(|date| json!(date)));
    put("product_id", given.product_id.map(|id| json!(id)));
    put(
        "harvest",
        given.harvest.map(|harvest| match harvest {
            HarvestChoice::Current => json!("current"),
            HarvestChoice::Fixed(id) => json!(id),
        }),
    );
    put("season", given.season.map(|season| json!(season.as_str())));
    put("owner", given.owner.map(|owner| json!(owner.as_str())));
    put("unit", given.unit.map(|unit| json!(unit.as_str())));
    let mut state = Map::new();
    state.insert("metric".to_string(), json!(leaf.metric().as_str()));
    if !params.is_empty() {
        state.insert("params".to_string(), Value::Object(params));
    }
    Value::Object(state)
}

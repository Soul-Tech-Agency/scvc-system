use serde_json::{Map, Value, json};

use crate::enterprise::entities::card::{Card, NUMBER};
use crate::enterprise::value_objects::formula::{Formula, HarvestChoice, MetricLeaf};

pub fn cards_state(cards: &[Card]) -> Value {
    json!({ "cards": cards.iter().map(card_state).collect::<Vec<_>>() })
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

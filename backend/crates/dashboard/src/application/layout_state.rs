use serde_json::{Map, Value, json};

use crate::enterprise::entities::card::{Card, Layout, NUMBER, Slot};
use crate::enterprise::entities::chart_card::{CHART, ChartCard};
use crate::enterprise::value_objects::formula::{Formula, HarvestChoice, MetricLeaf};
use crate::enterprise::value_objects::ready_chart::ReadyChart;

pub fn layout_state(layout: &Layout) -> Value {
    let cards: Vec<Value> = layout
        .slots()
        .iter()
        .map(|slot| match slot {
            Slot::Readable(card) => card_state(card),
            Slot::Chart(card) => chart_state(card),
            Slot::Unsupported(card) => card.stored().clone(),
        })
        .collect();
    json!({ "cards": cards })
}

/// The JSON pointers of the personal data in `layout_state`: each title, and the whole of a
/// card this build cannot read.
pub fn personal_fields(layout: &Layout) -> Vec<String> {
    layout
        .slots()
        .iter()
        .enumerate()
        .map(|(index, slot)| match slot {
            Slot::Readable(_) | Slot::Chart(_) => format!("/cards/{index}/title"),
            Slot::Unsupported(_) => format!("/cards/{index}"),
        })
        .collect()
}

/// The JSON pointers of everything in a stored layout that cannot be read at all.
pub fn every_field(state: &Value) -> Vec<String> {
    state
        .as_object()
        .into_iter()
        .flat_map(Map::keys)
        .map(|key| format!("/{}", key.replace('~', "~0").replace('/', "~1")))
        .collect()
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

fn chart_state(card: &ChartCard) -> Value {
    json!({
        "id": card.id(),
        "kind": CHART,
        "title": card.title(),
        "width": card.width(),
        "ready": {
            "chart": card.ready().id().as_str(),
            "options": options_state(card.ready()),
        },
    })
}

pub fn options_state(ready: &ReadyChart) -> Value {
    let given = ready.options();
    let options: Map<String, Value> = [
        ("months", given.months.map(|months| json!(months.count()))),
        ("period", given.period.map(|period| json!(period.as_str()))),
        ("account_id", given.account_id.map(|id| json!(id))),
        ("category_id", given.category_id.map(|id| json!(id))),
    ]
    .into_iter()
    .filter_map(|(name, value)| Some((name.to_string(), value?)))
    .collect();
    Value::Object(options)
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

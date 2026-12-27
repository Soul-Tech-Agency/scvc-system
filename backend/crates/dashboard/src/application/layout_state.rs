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

/// The JSON pointers of the personal data in `layout_state`: each title, each field of the
/// presentation kept without being accepted, whose content nothing here checks, and the whole of
/// a card this build cannot read.
pub fn personal_fields(layout: &Layout) -> Vec<String> {
    layout
        .slots()
        .iter()
        .enumerate()
        .flat_map(|(index, slot)| match slot {
            Slot::Readable(card) => read_card_fields(index, card.unaccepted()),
            Slot::Chart(card) => read_card_fields(index, card.unaccepted()),
            Slot::Unsupported(_) => vec![format!("/cards/{index}")],
        })
        .collect()
}

fn read_card_fields<'a>(index: usize, unaccepted: impl Iterator<Item = &'a str>) -> Vec<String> {
    std::iter::once("title")
        .chain(unaccepted)
        .map(|name| format!("/cards/{index}/{name}"))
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
    let mut state = card.presentation().clone();
    state.insert("id".to_string(), json!(card.id()));
    state.insert("kind".to_string(), json!(NUMBER));
    state.insert("title".to_string(), json!(card.title()));
    state.insert("width".to_string(), json!(card.width()));
    state.insert("format".to_string(), json!(card.format().as_str()));
    state.insert("formula".to_string(), formula_state(card.formula()));
    Value::Object(state)
}

fn chart_state(card: &ChartCard) -> Value {
    let mut state = card.presentation().clone();
    state.insert("id".to_string(), json!(card.id()));
    state.insert("kind".to_string(), json!(CHART));
    state.insert("title".to_string(), json!(card.title()));
    state.insert("width".to_string(), json!(card.width()));
    state.insert(
        "ready".to_string(),
        json!({
            "chart": card.ready().id().as_str(),
            "options": options_state(card.ready()),
        }),
    );
    Value::Object(state)
}

pub fn options_state(ready: &ReadyChart) -> Value {
    let given = ready.options();
    let options: Map<String, Value> = [
        ("months", given.months.map(|months| json!(months.count()))),
        ("period", given.period.map(|period| json!(period.as_str()))),
        ("account_id", given.account_id.map(|id| json!(id))),
        ("category_id", given.category_id.map(|id| json!(id))),
        ("product_id", given.product_id.map(|id| json!(id))),
        ("harvest", given.harvest.map(|id| json!(id))),
        ("crop", given.crop.map(|crop| json!(crop.as_str()))),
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
        Formula::Card(id) => json!({ "card": id }),
        Formula::Operation { operator, args } => json!({
            "op": operator.as_str(),
            "args": args.iter().map(formula_state).collect::<Vec<_>>(),
        }),
        Formula::Aggregate { function, args } => json!({
            "fn": function.as_str(),
            "args": args.iter().map(formula_state).collect::<Vec<_>>(),
        }),
        Formula::If {
            condition,
            then,
            otherwise,
        } => json!({
            "fn": "if",
            "args": [
                {
                    "cmp": condition.comparator.as_str(),
                    "args": [formula_state(&condition.left), formula_state(&condition.right)],
                },
                formula_state(then),
                formula_state(otherwise),
            ],
        }),
        Formula::IfError { value, fallback } => json!({
            "fn": "if_error",
            "args": [formula_state(value), formula_state(fallback)],
        }),
        Formula::Absolute(value) => json!({ "fn": "abs", "args": [formula_state(value)] }),
        Formula::Round { value, places } => json!({
            "fn": "round",
            "args": [formula_state(value), { "const": places.get().to_string() }],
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
    put("category_id", given.category_id.map(|id| json!(id)));
    let mut state = Map::new();
    state.insert("metric".to_string(), json!(leaf.metric().as_str()));
    if !params.is_empty() {
        state.insert("params".to_string(), Value::Object(params));
    }
    Value::Object(state)
}

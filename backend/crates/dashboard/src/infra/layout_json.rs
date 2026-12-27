use std::collections::HashMap;

use chrono::NaiveDate;
use serde::de::Error;
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::card::{Card, Layout, NUMBER, PRESENTATION, Slot, too_many_cards};
use crate::enterprise::entities::chart_card::{CHART, ChartCard};
use crate::enterprise::entities::sent_layout::{SentCard, SentLayout};
use crate::enterprise::entities::unsupported_card::UnsupportedCard;
use crate::enterprise::value_objects::amount::Constant;
use crate::enterprise::value_objects::card_field::{CardField, MAX_CARDS, OptionField, PREVIEW};
use crate::enterprise::value_objects::card_format::CardFormat;
use crate::enterprise::value_objects::card_title::CardTitle;
use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::formula::{
    Aggregate, Comparator, Comparison, Formula, HarvestChoice, MAX_DEPTH, MetricLeaf, Params,
    Places, QuantityUnit, SeasonChoice, StockOwner, invalid, too_deep,
};
use crate::enterprise::value_objects::metric::Metric;
use crate::enterprise::value_objects::presentation::{
    Cells, SentPresentation, is_model, phone_order,
};
use crate::enterprise::value_objects::ready_chart::{
    ChartId, ChartOption, ChartOptions, ChartPeriod, Months, ReadyChart,
};
use crate::enterprise::value_objects::unit::Operator;

#[derive(Debug)]
pub enum LayoutError {
    Malformed,
    Refused(DomainError),
}

impl From<DomainError> for LayoutError {
    fn from(error: DomainError) -> Self {
        Self::Refused(error)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardJson {
    id: Uuid,
    kind: String,
    title: String,
    width: i64,
    format: String,
    formula: Value,
    #[serde(default, deserialize_with = "present_grid")]
    grid: Option<GridJson>,
    #[serde(default, deserialize_with = "present")]
    model: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    phone: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GridJson {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}

/// Tells a `null` from an absent field.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

/// Reads an object only: serde also takes a list for a struct.
fn present_grid<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<GridJson>, D::Error> {
    let object = Map::<String, Value>::deserialize(deserializer)?;
    present(Value::Object(object)).map_err(D::Error::custom)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChartCardJson {
    id: Uuid,
    kind: String,
    title: String,
    width: i64,
    ready: ReadyChartJson,
    #[serde(default, deserialize_with = "present_grid")]
    grid: Option<GridJson>,
    #[serde(default, deserialize_with = "present")]
    model: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    phone: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadyChartJson {
    chart: String,
    options: Map<String, Value>,
}

/// A card of either kind, to preview.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum AnyCardJson {
    Number(CardJson),
    Chart(ChartCardJson),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredLayoutJson {
    cards: Vec<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum SentCardJson {
    Unsupported(UnsupportedCardJson),
    Card(CardJson),
    Chart(ChartCardJson),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub struct UnsupportedCardJson {
    id: Uuid,
    kind: UnsupportedKind,
    title: Option<String>,
    width: Option<i64>,
    #[serde(default, deserialize_with = "present_grid")]
    grid: Option<GridJson>,
    #[serde(default, deserialize_with = "present")]
    phone: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum UnsupportedKind {
    Unsupported,
}

pub fn stored_layout(value: Value) -> Result<Layout, LayoutError> {
    let stored: StoredLayoutJson =
        serde_json::from_value(value).map_err(|_| LayoutError::Malformed)?;
    let slots = stored
        .cards
        .into_iter()
        .map(stored_card)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Layout::restore(slots)?)
}

fn stored_card(value: Value) -> Result<Slot, LayoutError> {
    let mut known = value.clone();
    let presentation = PRESENTATION
        .iter()
        .filter_map(|name| known.as_object_mut()?.remove_entry(*name))
        .collect();
    let read = CardJson::deserialize(&known)
        .ok()
        .and_then(|json| card(json, PREVIEW).ok());
    if let Some(card) = read {
        return Ok(Slot::Readable(card.with_presentation(presentation)));
    }
    let read = ChartCardJson::deserialize(&known)
        .ok()
        .and_then(|json| chart_card(json, PREVIEW).ok());
    if let Some(card) = read {
        return Ok(Slot::Chart(card.with_presentation(presentation)));
    }
    let id = value
        .get("id")
        .and_then(|id| Uuid::deserialize(id).ok())
        .ok_or(LayoutError::Malformed)?;
    Ok(Slot::Unsupported(UnsupportedCard::new(id, value)))
}

pub fn sent_layout(
    cards: Vec<SentCardJson>,
    removed: Vec<Uuid>,
) -> Result<SentLayout, LayoutError> {
    if cards.len() > MAX_CARDS {
        return Err(too_many_cards().into());
    }
    let mut presentations = HashMap::new();
    let cards = cards
        .into_iter()
        .enumerate()
        .map(|(index, json)| {
            let field = CardField::at(index);
            let (card, sent) = match json {
                SentCardJson::Unsupported(json) => (
                    SentCard::Unsupported(json.id),
                    presentation(json.grid, None, json.phone, field)?,
                ),
                SentCardJson::Card(mut json) => {
                    let (grid, model, phone) =
                        (json.grid.take(), json.model.take(), json.phone.take());
                    let card = card(json, field)?;
                    let sent = presentation(grid, model, phone, field)?;
                    (SentCard::Readable(card), sent)
                }
                SentCardJson::Chart(mut json) => {
                    let (grid, model, phone) =
                        (json.grid.take(), json.model.take(), json.phone.take());
                    let card = chart_card(json, field)?;
                    let sent = presentation(grid, model, phone, field)?;
                    (SentCard::Chart(card), sent)
                }
            };
            presentations.insert(card.id(), sent);
            Ok(card)
        })
        .collect::<Result<Vec<_>, LayoutError>>()?;
    Ok(SentLayout::new(cards, removed)?.with_presentations(presentations))
}

fn presentation(
    grid: Option<GridJson>,
    model: Option<Option<String>>,
    phone: Option<i64>,
    field: CardField,
) -> Result<SentPresentation, LayoutError> {
    if model.iter().flatten().any(|model| !is_model(model)) {
        return Err(invalid(field.model, "Não foi possível ler o modelo deste card.").into());
    }
    let phone = phone
        .map(|order| {
            phone_order(order)
                .ok_or_else(|| invalid(field.phone, "Não foi possível guardar a ordem dos cards. Recarregue a página e tente de novo."))
        })
        .transpose()?;
    Ok(SentPresentation {
        grid: grid.map(|GridJson { x, y, w, h }| Cells { x, y, w, h }),
        model,
        phone,
    })
}

/// The card without its presentation, which changes no value.
pub fn card(json: CardJson, field: CardField) -> Result<Card, LayoutError> {
    if json.kind != NUMBER {
        return Err(LayoutError::Malformed);
    }
    let format = CardFormat::parse(&json.format).ok_or(LayoutError::Malformed)?;
    let title = CardTitle::new(&json.title, field.title)?;
    let formula = formula(&json.formula, 1, field.formula)?;
    let by_month = |leaf: &MetricLeaf| leaf.metric().reads_only_month();
    if formula.metrics().iter().any(by_month) {
        return Err(invalid(
            field.formula,
            "Este número só existe mês a mês e não entra em um card de número. Escolha outro.",
        )
        .into());
    }
    Ok(Card::new(
        json.id, title, json.width, format, formula, field,
    )?)
}

/// The chart without its presentation, which changes no value.
pub fn chart_card(json: ChartCardJson, field: CardField) -> Result<ChartCard, LayoutError> {
    if json.kind != CHART {
        return Err(LayoutError::Malformed);
    }
    let chart = ChartId::parse(&json.ready.chart).ok_or(LayoutError::Malformed)?;
    let title = CardTitle::new(&json.title, field.title)?;
    let options = chart_options(chart, &json.ready.options, field.options)?;
    let ready = ReadyChart::new(chart, options, field.options)?;
    Ok(ChartCard::new(json.id, title, json.width, ready, field)?)
}

fn chart_options(
    chart: ChartId,
    given: &Map<String, Value>,
    field: OptionField,
) -> Result<ChartOptions, LayoutError> {
    let mut options = ChartOptions::default();
    for (name, value) in given {
        let option = ChartOption::parse(name).ok_or(LayoutError::Malformed)?;
        let field = option_field(option, field);
        if !chart.options().contains(&option) {
            return Err(invalid(field, "Este gráfico não tem essa opção.").into());
        }
        let text = value.as_str();
        let id = || text.and_then(|text| text.parse().ok());
        let read = match option {
            ChartOption::Months => set(&mut options.months, value.as_u64().and_then(Months::of)),
            ChartOption::Period => set(&mut options.period, text.and_then(ChartPeriod::parse)),
            ChartOption::AccountId => set(&mut options.account_id, id()),
            ChartOption::CategoryId => set(&mut options.category_id, id()),
            ChartOption::ProductId => set(&mut options.product_id, id()),
            ChartOption::Harvest => set(&mut options.harvest, id()),
            ChartOption::Crop => set(&mut options.crop, text.and_then(Crop::parse)),
        };
        if !read {
            return Err(invalid(field, "Não foi possível ler esta opção do gráfico.").into());
        }
    }
    Ok(options)
}

fn option_field(option: ChartOption, field: OptionField) -> &'static str {
    match option {
        ChartOption::Months => field.months,
        ChartOption::Period => field.period,
        ChartOption::AccountId => field.account_id,
        ChartOption::CategoryId => field.category_id,
        ChartOption::ProductId => field.product_id,
        ChartOption::Harvest => field.harvest,
        ChartOption::Crop => field.crop,
    }
}

fn unreadable(field: &'static str) -> LayoutError {
    invalid(field, "Não foi possível ler a fórmula deste card.").into()
}

fn formula(value: &Value, depth: usize, field: &'static str) -> Result<Formula, LayoutError> {
    if depth > MAX_DEPTH {
        return Err(too_deep(field).into());
    }
    let object = value.as_object().ok_or_else(|| unreadable(field))?;
    if object.contains_key("metric") {
        only(object, &["metric", "params"])?;
        return metric(object, field);
    }
    if object.contains_key("const") {
        only(object, &["const"])?;
        return object
            .get("const")
            .and_then(Value::as_str)
            .and_then(Constant::parse)
            .map(Formula::Constant)
            .ok_or_else(|| {
                invalid(
                    field,
                    "O número fixo tem no máximo 13 dígitos inteiros e 6 decimais.",
                )
                .into()
            });
    }
    if object.contains_key("card") {
        only(object, &["card"])?;
        return object
            .get("card")
            .and_then(Value::as_str)
            .and_then(|id| id.parse().ok())
            .map(Formula::Card)
            .ok_or_else(|| unreadable(field));
    }
    if object.contains_key("fn") {
        only(object, &["fn", "args"])?;
        return function(object, depth, field);
    }
    only(object, &["op", "args"])?;
    let operator = object
        .get("op")
        .and_then(Value::as_str)
        .and_then(Operator::parse)
        .ok_or_else(|| unreadable(field))?;
    let args = formulas(args(object, field)?, depth, field)?;
    Ok(Formula::operation(operator, args, field)?)
}

fn args<'a>(
    object: &'a Map<String, Value>,
    field: &'static str,
) -> Result<&'a [Value], LayoutError> {
    object
        .get("args")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| unreadable(field))
}

fn formulas(
    args: &[Value],
    depth: usize,
    field: &'static str,
) -> Result<Vec<Formula>, LayoutError> {
    args.iter()
        .map(|arg| formula(arg, depth + 1, field))
        .collect()
}

fn function(
    object: &Map<String, Value>,
    depth: usize,
    field: &'static str,
) -> Result<Formula, LayoutError> {
    let name = object
        .get("fn")
        .and_then(Value::as_str)
        .ok_or_else(|| unreadable(field))?;
    let args = args(object, field)?;
    if let Some(function) = Aggregate::parse(name) {
        let args = formulas(args, depth, field)?;
        return Ok(Formula::aggregate(function, args, field)?);
    }
    let inner = |arg: &Value| formula(arg, depth + 1, field).map(Box::new);
    Ok(match (name, args) {
        ("if", [condition, then, otherwise]) => Formula::If {
            condition: Box::new(comparison(condition, depth + 1, field)?),
            then: inner(then)?,
            otherwise: inner(otherwise)?,
        },
        ("if_error", [value, fallback]) => Formula::IfError {
            value: inner(value)?,
            fallback: inner(fallback)?,
        },
        ("abs", [value]) => Formula::Absolute(inner(value)?),
        ("round", [value, places]) => Formula::Round {
            value: inner(value)?,
            places: rounding_places(places, field)?,
        },
        ("if" | "if_error" | "abs" | "round", _) => {
            return Err(invalid(
                field,
                "Uma função da fórmula tem números a mais ou a menos.",
            )
            .into());
        }
        _ => return Err(unreadable(field)),
    })
}

fn comparison(value: &Value, depth: usize, field: &'static str) -> Result<Comparison, LayoutError> {
    let object = value
        .as_object()
        .filter(|object| object.contains_key("cmp"))
        .ok_or_else(|| {
            invalid(
                field,
                "SE começa com uma comparação entre dois números, como 5>3.",
            )
        })?;
    only(object, &["cmp", "args"])?;
    let comparator = object
        .get("cmp")
        .and_then(Value::as_str)
        .and_then(Comparator::parse)
        .ok_or_else(|| unreadable(field))?;
    let [left, right] = args(object, field)? else {
        return Err(unreadable(field));
    };
    Ok(Comparison {
        comparator,
        left: formula(left, depth + 1, field)?,
        right: formula(right, depth + 1, field)?,
    })
}

fn rounding_places(value: &Value, field: &'static str) -> Result<Places, LayoutError> {
    value
        .as_object()
        .filter(|object| object.len() == 1)
        .and_then(|object| object.get("const"))
        .and_then(Value::as_str)
        .and_then(Places::parse)
        .ok_or_else(|| {
            invalid(
                field,
                "ARRED precisa de um número fixo de 0 a 6 para as casas decimais.",
            )
            .into()
        })
}

fn only(object: &Map<String, Value>, names: &[&str]) -> Result<(), LayoutError> {
    if object.keys().all(|key| names.contains(&key.as_str())) {
        Ok(())
    } else {
        Err(LayoutError::Malformed)
    }
}

fn metric(object: &Map<String, Value>, field: &'static str) -> Result<Formula, LayoutError> {
    let metric = object
        .get("metric")
        .and_then(Value::as_str)
        .and_then(Metric::parse)
        .ok_or_else(|| invalid(field, "Este número não existe no catálogo."))?;
    let params = match object.get("params") {
        None => Params::default(),
        Some(Value::Object(given)) => params(given, field)?,
        Some(_) => return Err(unreadable(field)),
    };
    Ok(Formula::Metric(MetricLeaf::new(metric, params, field)?))
}

fn params(given: &Map<String, Value>, field: &'static str) -> Result<Params, LayoutError> {
    let mut params = Params::default();
    for (name, value) in given {
        let known = [
            "account_id",
            "due_until",
            "product_id",
            "harvest",
            "season",
            "owner",
            "unit",
            "category_id",
        ];
        if !known.contains(&name.as_str()) {
            return Err(LayoutError::Malformed);
        }
        let text = value.as_str().ok_or_else(|| unreadable(field))?;
        let read = match name.as_str() {
            "account_id" => set(&mut params.account_id, text.parse().ok()),
            "due_until" => set(
                &mut params.due_until,
                NaiveDate::parse_from_str(text, "%Y-%m-%d").ok(),
            ),
            "product_id" => set(&mut params.product_id, text.parse().ok()),
            "category_id" => set(&mut params.category_id, text.parse().ok()),
            "harvest" if text == "current" => {
                set(&mut params.harvest, Some(HarvestChoice::Current))
            }
            "harvest" => set(
                &mut params.harvest,
                text.parse().ok().map(HarvestChoice::Fixed),
            ),
            "season" => set(&mut params.season, SeasonChoice::parse(text)),
            "owner" => set(&mut params.owner, StockOwner::parse(text)),
            _ => set(&mut params.unit, QuantityUnit::parse(text)),
        };
        if !read {
            return Err(unreadable(field));
        }
    }
    Ok(params)
}

fn set<T>(slot: &mut Option<T>, value: Option<T>) -> bool {
    *slot = value;
    slot.is_some()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::layout_state::{formula_state, layout_state};

    fn card_json(formula: Value) -> Value {
        json!({
            "id": Uuid::now_v7(), "kind": "number", "title": "Caixa", "width": 1,
            "format": "auto", "formula": formula,
        })
    }

    fn send(cards: Value) -> Result<SentLayout, LayoutError> {
        let cards = serde_json::from_value(cards).map_err(|_| LayoutError::Malformed)?;
        sent_layout(cards, Vec::new())
    }

    fn read(formula: Value) -> Result<SentLayout, LayoutError> {
        send(json!([
            card_json(json!({ "const": "1" })),
            card_json(formula)
        ]))
    }

    fn refused(formula: Value) -> bool {
        matches!(
            read(formula),
            Err(LayoutError::Refused(DomainError::Invalid {
                field: "cards/1/formula",
                ..
            }))
        )
    }

    #[test]
    fn a_layout_is_written_and_read_back_the_same() {
        let id = Uuid::now_v7();
        let formula = json!({ "op": "div", "args": [
            { "op": "add", "args": [
                { "metric": "finance.account_balance", "params": { "account_id": id } },
                { "metric": "finance.receivable_open", "params": { "due_until": "2026-12-31" } },
                { "const": "-0.10" },
            ] },
            { "metric": "inventory.stock", "params": {
                "product_id": id, "harvest": "current", "season": "none",
                "owner": "third_parties", "unit": "t",
            } },
        ] });
        let state = json!({ "cards": [card_json(formula), card_json(json!({
            "metric": "finance.position_sold", "params": { "product_id": id, "harvest": id },
        }))] });

        let layout = stored_layout(state.clone()).unwrap();

        assert_eq!(layout_state(&layout), state);
    }

    #[test]
    fn a_number_card_refuses_a_figure_that_reads_only_month() {
        let one = json!({ "const": "1" });
        let id = Uuid::now_v7();
        for (metric, params) in [
            ("finance.money_in", json!({})),
            ("finance.money_out", json!({ "account_id": id })),
            ("finance.expenses_without_personnel", json!({})),
            ("finance.expenses_with_personnel", json!({})),
            ("finance.category_amount", json!({ "category_id": id })),
            ("finance.grain_bought", json!({ "product_id": id })),
            (
                "finance.grain_sold",
                json!({ "product_id": id, "harvest": id }),
            ),
            ("finance.grain_bought_value", json!({ "product_id": id })),
            ("finance.grain_sold_value", json!({ "product_id": id })),
            ("finance.month_purchase_price", json!({ "product_id": id })),
            ("finance.month_sale_price", json!({ "product_id": id })),
        ] {
            let leaf = json!({ "metric": metric, "params": params });
            let condition = json!({ "cmp": "gt", "args": [leaf, one] });
            let equal = json!({ "cmp": "eq", "args": [one, one] });
            for formula in [
                leaf.clone(),
                json!({ "op": "add", "args": [{ "metric": "finance.account_balance" }, leaf] }),
                json!({ "fn": "if", "args": [condition, one, one] }),
                json!({ "fn": "if", "args": [equal, one, leaf] }),
                json!({ "fn": "if_error", "args": [one, leaf] }),
            ] {
                assert!(super::formula(&formula, 1, "formula").is_ok(), "{formula}");
                assert!(refused(formula.clone()), "{formula}");
                let state = json!({ "cards": [card_json(formula)] });
                let layout = stored_layout(state.clone()).unwrap();
                assert!(matches!(layout.slots(), [Slot::Unsupported(_)]));
                assert_eq!(layout_state(&layout), state);
            }
        }
    }

    #[test]
    fn the_filters_of_a_figure_by_month_are_written_and_read_back_the_same() {
        let id = Uuid::now_v7();
        let leaf = |metric: &str, params: Value| json!({ "metric": metric, "params": params });
        for formula in [
            leaf("finance.category_amount", json!({ "category_id": id })),
            leaf("finance.money_in", json!({ "account_id": id })),
            leaf(
                "finance.grain_bought",
                json!({ "product_id": id, "harvest": id }),
            ),
        ] {
            let read = super::formula(&formula, 1, "formula").unwrap();
            assert_eq!(formula_state(&read), formula);
        }
        for formula in [
            json!({ "metric": "finance.category_amount" }),
            leaf("finance.category_amount", json!({ "category_id": "x" })),
            leaf(
                "finance.expenses_with_personnel",
                json!({ "category_id": id }),
            ),
            leaf("finance.account_balance", json!({ "category_id": id })),
            leaf("finance.grain_bought", json!({ "harvest": id })),
            leaf(
                "finance.grain_bought",
                json!({ "product_id": id, "season": "first" }),
            ),
            leaf("finance.money_in", json!({ "product_id": id })),
        ] {
            assert!(
                matches!(
                    super::formula(&formula, 1, "formula"),
                    Err(LayoutError::Refused(DomainError::Invalid {
                        field: "formula",
                        ..
                    }))
                ),
                "{formula}"
            );
        }
    }

    #[test]
    fn every_function_is_written_and_read_back_with_its_name() {
        let one = json!({ "const": "1" });
        let two = json!({ "const": "2.50" });
        let compared = |cmp: &str| {
            let condition = json!({ "cmp": cmp, "args": [one, two] });
            json!({ "fn": "if", "args": [condition, two, one] })
        };
        let mut formulas: Vec<Value> = ["eq", "ne", "lt", "le", "gt", "ge"].map(compared).to_vec();
        for name in ["sum", "avg", "min", "max"] {
            formulas.push(json!({ "fn": name, "args": [one, two, one] }));
        }
        formulas.extend([
            json!({ "fn": "if_error", "args": [one, two] }),
            json!({ "fn": "abs", "args": [{ "card": Uuid::now_v7() }] }),
            json!({ "card": Uuid::now_v7() }),
            json!({ "fn": "round", "args": [{ "fn": "abs", "args": [one] }, { "const": "6" }] }),
        ]);
        for formula in formulas {
            let state = json!({ "cards": [card_json(formula.clone())] });

            let layout = stored_layout(state.clone()).unwrap();

            assert_eq!(layout.cards().len(), 1, "{formula}");
            assert_eq!(layout_state(&layout), state);
            assert!(read(formula).is_ok());
        }
    }

    #[test]
    fn a_function_out_of_its_shape_is_refused_on_the_formula() {
        let one = json!({ "const": "1" });
        let equal = json!({ "cmp": "eq", "args": [one, one] });
        for formula in [
            json!({ "fn": "median", "args": [one, one] }),
            json!({ "fn": "SUM", "args": [one, one] }),
            json!({ "fn": 1, "args": [one, one] }),
            json!({ "fn": "sum" }),
            json!({ "fn": "sum", "args": [one] }),
            json!({ "fn": "max", "args": vec![one.clone(); 13] }),
            json!({ "fn": "if", "args": [equal, one] }),
            json!({ "fn": "if", "args": [equal, one, one, one] }),
            json!({ "fn": "if", "args": [one, one, one] }),
            json!({ "fn": "if", "args": [{ "cmp": "like", "args": [one, one] }, one, one] }),
            json!({ "fn": "if", "args": [{ "cmp": "eq", "args": [one] }, one, one] }),
            json!({ "fn": "if", "args": [{ "cmp": "eq", "args": [one, one, one] }, one, one] }),
            json!({ "fn": "if_error", "args": [one] }),
            json!({ "fn": "abs", "args": [one, one] }),
            json!({ "fn": "round", "args": [one] }),
            json!({ "fn": "round", "args": [one, { "const": "7" }] }),
            json!({ "fn": "round", "args": [one, { "const": "2.0" }] }),
            json!({ "fn": "round", "args": [one, { "const": 2 }] }),
            json!({ "fn": "round", "args": [one, { "metric": "inventory.negative_count" }] }),
        ] {
            assert!(refused(formula.clone()), "{formula}");
        }
    }

    #[test]
    fn a_comparison_outside_the_condition_is_malformed() {
        let one = json!({ "const": "1" });
        let equal = json!({ "cmp": "eq", "args": [one, one] });
        for formula in [
            equal.clone(),
            json!({ "fn": "sum", "args": [equal, one] }),
            json!({ "fn": "if", "args": [equal, equal, one] }),
            json!({ "fn": "if", "args": [{ "cmp": "eq", "args": [equal, one] }, one, one] }),
            json!({ "op": "add", "args": [equal, one] }),
            json!({ "fn": "abs", "args": [one], "label": "x" }),
        ] {
            assert!(
                matches!(read(formula.clone()), Err(LayoutError::Malformed)),
                "{formula}"
            );
        }
    }

    #[test]
    fn a_tree_deeper_than_24_is_refused_and_one_of_24_accepted() {
        let nested = |levels: usize| {
            (1..levels).fold(
                json!({ "const": "1" }),
                |inner, _| json!({ "fn": "abs", "args": [inner] }),
            )
        };

        assert!(read(nested(24)).is_ok());
        assert!(refused(nested(25)));
        assert!(refused(nested(100)));
    }

    #[test]
    fn unknown_fields_are_malformed() {
        for formula in [
            json!({ "metric": "finance.account_balance", "extra": 1 }),
            json!({ "metric": "finance.account_balance", "params": { "company_id": "x" } }),
            json!({ "const": "1", "op": "add" }),
            json!({ "card": Uuid::now_v7(), "title": "Caixa" }),
            json!({ "op": "add", "args": [], "label": "x" }),
        ] {
            assert!(
                matches!(read(formula.clone()), Err(LayoutError::Malformed)),
                "{formula}"
            );
        }
    }

    #[test]
    fn anything_else_out_of_the_language_is_refused_on_the_formula() {
        for formula in [
            json!(1),
            json!({}),
            json!({ "metric": "payroll.total" }),
            json!({ "metric": "finance.account_balance", "params": [] }),
            json!({ "metric": "finance.account_balance", "params": { "account_id": "x" } }),
            json!({ "metric": "finance.receivable_open", "params": { "due_until": "31/12/2026" } }),
            json!({ "metric": "inventory.stock" }),
            json!({ "const": 1 }),
            json!({ "card": "Caixa" }),
            json!({ "card": 1 }),
            json!({ "const": "1,5" }),
            json!({ "op": "pow", "args": [{ "const": "1" }, { "const": "1" }] }),
            json!({ "op": "add", "args": [{ "const": "1" }] }),
            json!({ "op": "sub", "args": "x" }),
        ] {
            assert!(refused(formula.clone()), "{formula}");
        }
    }

    #[test]
    fn a_kind_or_a_format_out_of_the_list_is_malformed() {
        for (name, value) in [("kind", "chart"), ("format", "money")] {
            let mut json = card_json(json!({ "const": "1" }));
            json[name] = json!(value);
            assert!(matches!(send(json!([json])), Err(LayoutError::Malformed)));
        }
    }

    fn chart_json(chart: &str, options: Value) -> Value {
        json!({
            "id": Uuid::now_v7(), "kind": "chart", "title": "Meu gráfico", "width": 2,
            "ready": { "chart": chart, "options": options },
        })
    }

    fn valid_options(chart: ChartId) -> Value {
        let mut options = json!({});
        for option in chart.options() {
            options[option.as_str()] = match option {
                ChartOption::Months => json!(12),
                ChartOption::Period => json!("last_month"),
                ChartOption::Crop => json!("soybean"),
                _ => json!(Uuid::now_v7()),
            };
        }
        options
    }

    #[test]
    fn every_chart_is_written_and_read_back_the_same() {
        let cards: Vec<Value> = ChartId::ALL
            .iter()
            .map(|chart| chart_json(chart.as_str(), valid_options(*chart)))
            .collect();
        for few in cards.chunks(MAX_CARDS) {
            let state = json!({ "cards": few });

            let layout = stored_layout(state.clone()).unwrap();

            assert!(
                layout
                    .slots()
                    .iter()
                    .all(|slot| matches!(slot, Slot::Chart(_)))
            );
            assert!(layout.cards().is_empty());
            assert_eq!(layout_state(&layout), state);
            assert!(send(state["cards"].clone()).is_ok());
        }
    }

    #[test]
    fn a_bad_option_is_refused_on_its_own_field() {
        let id = Uuid::now_v7();
        for (chart, options, name) in [
            ("money_in_and_out", json!({}), "months"),
            ("money_in_and_out", json!({ "months": 7 }), "months"),
            ("money_in_and_out", json!({ "months": "6" }), "months"),
            (
                "money_in_and_out",
                json!({ "months": 6, "period": "this_month" }),
                "period",
            ),
            (
                "money_in_and_out",
                json!({ "months": 6, "account_id": "x" }),
                "account_id",
            ),
            (
                "money_in_and_out",
                json!({ "months": 6, "account_id": null }),
                "account_id",
            ),
            ("expenses_by_category", json!({}), "period"),
            (
                "expenses_by_category",
                json!({ "period": "next_month" }),
                "period",
            ),
            ("category_by_month", json!({ "months": 6 }), "category_id"),
            ("own_stock_by_month", json!({ "months": 6 }), "product_id"),
            ("own_stock_by_month", json!({ "product_id": id }), "months"),
            (
                "own_stock_by_month",
                json!({ "months": 6, "product_id": id, "harvest": "current" }),
                "harvest",
            ),
            (
                "board_price_by_month",
                json!({ "months": 6, "product_id": id, "harvest": id }),
                "harvest",
            ),
            ("expected_cash", json!({ "harvest": "current" }), "harvest"),
            ("expected_cash", json!({ "product_id": id }), "product_id"),
            ("expected_cash", json!({ "crop": "soybean" }), "crop"),
            ("harvested_by_month", json!({ "months": 6 }), "crop"),
            (
                "harvested_by_month",
                json!({ "months": 6, "crop": "soja" }),
                "crop",
            ),
            ("field_cost_per_hectare", json!({}), "harvest"),
            (
                "field_cost_per_hectare",
                json!({ "harvest": "current" }),
                "harvest",
            ),
        ] {
            let expected = format!("cards/1/ready/options/{name}");
            let cards = json!([
                card_json(json!({ "const": "1" })),
                chart_json(chart, options)
            ]);
            match send(cards) {
                Err(LayoutError::Refused(DomainError::Invalid { field, .. })) => {
                    assert_eq!(field, expected, "{chart}");
                }
                _ => panic!("{chart} {name}"),
            }
        }
    }

    #[test]
    fn a_chart_out_of_the_list_is_malformed_when_sent_and_kept_when_stored() {
        let good = chart_json("expected_cash", json!({}));
        let with = |pointer: &str, name: &str, value: Value| {
            let mut card = good.clone();
            card.pointer_mut(pointer).unwrap()[name] = value;
            card
        };
        for card in [
            chart_json("rain_by_month", json!({})),
            chart_json("expected_cash", json!({ "color": "red" })),
            with("", "kind", json!("number")),
            with("", "series", json!([])),
            with("", "format", json!("auto")),
            with("/ready", "extra", json!(1)),
        ] {
            assert!(
                matches!(send(json!([card])), Err(LayoutError::Malformed)),
                "{card}"
            );
            let layout = stored_layout(json!({ "cards": [card] })).unwrap();
            assert!(matches!(layout.slots(), [Slot::Unsupported(_)]), "{card}");
            assert_eq!(layout_state(&layout)["cards"][0], card);
        }
    }

    #[test]
    fn a_stored_card_out_of_the_language_is_kept_as_it_is_among_the_others() {
        let with = |name: &str, value: Value| {
            let mut json = card_json(json!({ "const": "1" }));
            json[name] = value;
            json
        };
        let chart = json!({
            "id": Uuid::now_v7(), "kind": "chart", "title": "Vendas", "width": 2, "months": 6,
            "format": "auto", "series": [{ "label": "Soja", "formula": { "const": "1" } }],
        });
        for unknown in [
            chart,
            with("kind", json!("table")),
            with("format", json!("money")),
            with("color", json!("red")),
            with("width", json!(4)),
            with("formula", json!({ "metric": "payroll.total" })),
            with(
                "formula",
                json!({ "fn": "median", "args": [{ "const": "1" }, { "const": "2" }] }),
            ),
            with("title", json!("x".repeat(61))),
            json!({ "id": Uuid::now_v7(), "kind": "number", "title": "Caixa", "width": 1 }),
            json!({ "id": Uuid::now_v7() }),
        ] {
            let known = card_json(json!({ "const": "1" }));
            let state = json!({ "cards": [known, unknown, card_json(json!({ "metric": "finance.account_balance" }))] });

            let layout = stored_layout(state.clone()).unwrap();

            assert_eq!(layout.cards().len(), 2, "{state}");
            assert_eq!(layout_state(&layout), state);
        }
    }

    #[test]
    fn a_stored_card_without_an_id_makes_the_layout_malformed() {
        for card in [json!({ "kind": "chart" }), json!({ "id": "1" }), json!("x")] {
            assert!(matches!(
                stored_layout(json!({ "cards": [card] })),
                Err(LayoutError::Malformed)
            ));
        }
    }

    #[test]
    fn an_unsupported_card_is_sent_with_its_id_and_at_most_its_title_and_width() {
        let id = Uuid::now_v7();
        for card in [
            json!({ "id": id, "kind": "unsupported" }),
            json!({ "id": id, "kind": "unsupported", "title": "Vendas", "width": 2 }),
        ] {
            let sent = send(json!([card])).unwrap();
            let expected = SentLayout::new(vec![SentCard::Unsupported(id)], vec![]).unwrap();
            let nothing = HashMap::from([(id, SentPresentation::default())]);
            assert_eq!(sent, expected.with_presentations(nothing));
        }
        let mut full = card_json(json!({ "const": "1" }));
        full["kind"] = json!("unsupported");
        for card in [
            full,
            json!({ "id": id, "kind": "unsupported", "months": 6 }),
            json!({ "kind": "unsupported" }),
        ] {
            assert!(matches!(send(json!([card])), Err(LayoutError::Malformed)));
        }
    }
}

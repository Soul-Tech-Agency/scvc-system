use serde_json::{Map, Value, json};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::{
    Card, CardType, Expression, Formula, FormulaFormat, Layout, MAX_CARDS, MAX_DEPTH, MAX_METRICS,
    MetricRef, Operator, Per, SCHEMA_VERSION, invalid_layout,
};

type Fields<'a> = &'a Map<String, Value>;

pub(crate) fn parse(value: &Value) -> Result<Layout, DomainError> {
    let root =
        object(value, &[], &["schema_version", "cards"]).ok_or_else(|| invalid_layout("layout"))?;
    let schema_version = root
        .get("schema_version")
        .and_then(Value::as_i64)
        .ok_or_else(|| invalid_layout("schema_version"))?;
    if schema_version != SCHEMA_VERSION {
        return Err(invalid_layout("schema_version"));
    }
    let cards = root
        .get("cards")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid_layout("cards"))?;
    if cards.len() > MAX_CARDS {
        return Err(invalid_layout("cards"));
    }
    let cards = cards
        .iter()
        .enumerate()
        .map(|(index, card)| {
            parse_card(card).map_err(|field| match field.is_empty() {
                true => invalid_layout(&format!("card {}", index + 1)),
                false => invalid_layout(&format!("card {}, {field}", index + 1)),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Layout::new(schema_version, cards)
}

fn object<'a>(value: &'a Value, optional: &[&str], required: &[&str]) -> Option<Fields<'a>> {
    let fields = value.as_object()?;
    let known = fields
        .keys()
        .all(|k| required.contains(&k.as_str()) || optional.contains(&k.as_str()));
    let complete = required.iter().all(|k| fields.contains_key(*k));
    (known && complete).then_some(fields)
}

fn optional<'a>(fields: Fields<'a>, key: &str) -> Option<&'a Value> {
    fields.get(key).filter(|v| !v.is_null())
}

fn uuid(value: &Value) -> Option<Uuid> {
    value.as_str().and_then(|s| Uuid::parse_str(s).ok())
}

fn parse_card(value: &Value) -> Result<Card, String> {
    let fields = object(
        value,
        &["title", "formula"],
        &["id", "type", "x", "y", "w", "h", "metrics"],
    )
    .ok_or("")?;
    let int = |key: &str| {
        fields
            .get(key)
            .and_then(Value::as_i64)
            .ok_or(key.to_string())
    };
    let title = match optional(fields, "title") {
        None => None,
        Some(title) => Some(title.as_str().ok_or("title")?.to_string()),
    };
    let metrics = fields
        .get("metrics")
        .and_then(Value::as_array)
        .ok_or("metrics")?;
    if metrics.len() > MAX_METRICS {
        return Err("metrics".into());
    }
    let metrics = metrics
        .iter()
        .enumerate()
        .map(|(index, metric)| parse_metric(metric, true).ok_or(format!("metrics[{index}]")))
        .collect::<Result<Vec<_>, _>>()?;
    let formula = match optional(fields, "formula") {
        None => None,
        Some(formula) => Some(parse_formula(formula)?),
    };
    Ok(Card {
        id: fields.get("id").and_then(uuid).ok_or("id")?,
        card_type: fields
            .get("type")
            .and_then(Value::as_str)
            .and_then(CardType::parse)
            .ok_or("type")?,
        title,
        x: int("x")?,
        y: int("y")?,
        w: int("w")?,
        h: int("h")?,
        metrics,
        formula,
    })
}

fn parse_metric(value: &Value, with_per: bool) -> Option<MetricRef> {
    let allowed: &[&str] = if with_per {
        &["product_id", "account_id", "per"]
    } else {
        &["product_id", "account_id"]
    };
    let fields = object(value, allowed, &["metric"])?;
    let id = |key: &str| match optional(fields, key) {
        None => Some(None),
        Some(value) => uuid(value).map(Some),
    };
    Some(MetricRef {
        metric: fields.get("metric")?.as_str()?.to_string(),
        product_id: id("product_id")?,
        account_id: id("account_id")?,
        per: match optional(fields, "per") {
            None => None,
            Some(per) => Some(Per::parse(per.as_str()?)?),
        },
    })
}

fn parse_formula(value: &Value) -> Result<Formula, String> {
    let fields = object(value, &[], &["format", "decimals", "expression"]).ok_or("formula")?;
    Ok(Formula {
        format: fields
            .get("format")
            .and_then(Value::as_str)
            .and_then(FormulaFormat::parse)
            .ok_or("formula.format")?,
        decimals: fields
            .get("decimals")
            .and_then(Value::as_i64)
            .ok_or("formula.decimals")?,
        expression: parse_expression(&fields["expression"], 1).ok_or("formula.expression")?,
    })
}

fn parse_expression(value: &Value, depth: usize) -> Option<Expression> {
    if depth > MAX_DEPTH {
        return None;
    }
    let fields = value.as_object()?;
    if fields.contains_key("const") {
        let fields = object(value, &[], &["const"])?;
        return Some(Expression::Const(fields["const"].as_str()?.to_string()));
    }
    if fields.contains_key("metric") {
        let fields = object(value, &[], &["metric"])?;
        return parse_metric(&fields["metric"], false).map(Expression::Metric);
    }
    let fields = object(value, &[], &["op", "left", "right"])?;
    Some(Expression::Op {
        op: Operator::parse(fields["op"].as_str()?)?,
        left: Box::new(parse_expression(&fields["left"], depth + 1)?),
        right: Box::new(parse_expression(&fields["right"], depth + 1)?),
    })
}

pub(crate) fn to_json(layout: &Layout) -> Value {
    json!({
        "schema_version": SCHEMA_VERSION,
        "cards": layout.cards().iter().map(card_json).collect::<Vec<_>>(),
    })
}

fn card_json(card: &Card) -> Value {
    let mut value = json!({
        "id": card.id,
        "type": card.card_type.as_str(),
        "title": card.title,
        "x": card.x,
        "y": card.y,
        "w": card.w,
        "h": card.h,
        "metrics": card.metrics.iter().map(metric_json).collect::<Vec<_>>(),
    });
    if let Some(formula) = &card.formula {
        value["formula"] = json!({
            "format": formula.format.as_str(),
            "decimals": formula.decimals,
            "expression": expression_json(&formula.expression),
        });
    }
    value
}

fn metric_json(metric: &MetricRef) -> Value {
    let mut value = json!({ "metric": metric.metric });
    if let Some(id) = metric.product_id {
        value["product_id"] = json!(id);
    }
    if let Some(id) = metric.account_id {
        value["account_id"] = json!(id);
    }
    if let Some(per) = metric.per {
        value["per"] = json!(per.as_str());
    }
    value
}

fn expression_json(expression: &Expression) -> Value {
    match expression {
        Expression::Const(value) => json!({ "const": value }),
        Expression::Metric(metric) => json!({ "metric": metric_json(metric) }),
        Expression::Op { op, left, right } => json!({
            "op": op.as_str(),
            "left": expression_json(left),
            "right": expression_json(right),
        }),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sample() -> Value {
        json!({
            "schema_version": 1,
            "cards": [
                { "id": "0193a000-0000-7000-8000-000000000001", "type": "number", "title": "Milho no armazém",
                  "x": 0, "y": 0, "w": 3, "h": 2,
                  "metrics": [ { "metric": "stock.total", "product_id": "0193a000-0000-7000-8000-0000000000aa" } ] },
                { "id": "0193a000-0000-7000-8000-000000000002", "type": "bar", "title": null,
                  "x": 3, "y": 0, "w": 6, "h": 4,
                  "metrics": [ { "metric": "scale.inbound.net_weight", "per": "product" },
                               { "metric": "scale.outbound.net_weight", "per": "product" } ] },
                { "id": "0193a000-0000-7000-8000-000000000003", "type": "formula", "title": "Compromisso estimado",
                  "x": 9, "y": 0, "w": 3, "h": 2, "metrics": [],
                  "formula": { "format": "brl", "decimals": 2,
                    "expression": { "op": "mul",
                      "left": { "metric": { "metric": "stock.total", "product_id": "0193a000-0000-7000-8000-0000000000aa" } },
                      "right": { "const": "2.5" } } } }
            ]
        })
    }

    fn error(value: Value) -> Option<String> {
        match parse(&value) {
            Err(DomainError::Invalid {
                field: "layout",
                message,
            }) => Some(
                message
                    .replace("Painel inválido: ", "")
                    .trim_end_matches('.')
                    .to_string(),
            ),
            Err(other) => Some(format!("{other:?}")),
            Ok(_) => None,
        }
    }

    fn changed(change: impl FnOnce(&mut Value)) -> Option<String> {
        let mut value = sample();
        change(&mut value);
        error(value)
    }

    #[test]
    fn the_contract_example_round_trips_unchanged() {
        let layout = parse(&sample()).unwrap();

        assert_eq!(to_json(&layout), sample());
        assert_eq!(parse(&to_json(&layout)).unwrap(), layout);
    }

    #[test]
    fn absent_and_null_optionals_are_the_same_and_stored_one_way() {
        let mut value = sample();
        value["cards"][0].as_object_mut().unwrap().remove("title");
        value["cards"][1]["metrics"][0]["product_id"] = Value::Null;
        value["cards"][0]["formula"] = Value::Null;

        let stored = to_json(&parse(&value).unwrap());

        assert_eq!(stored["cards"][0]["title"], Value::Null);
        assert!(stored["cards"][0].get("formula").is_none());
        assert!(stored["cards"][1]["metrics"][0].get("product_id").is_none());
    }

    #[test]
    fn refuses_unknown_fields_anywhere() {
        assert_eq!(
            changed(|v| v["extra"] = json!(1)).as_deref(),
            Some("layout")
        );
        assert_eq!(
            changed(|v| v["cards"][0]["color"] = json!("red")).as_deref(),
            Some("card 1")
        );
        assert_eq!(
            changed(|v| v["cards"][0]["metrics"][0]["label"] = json!("x")).as_deref(),
            Some("card 1, metrics[0]")
        );
        assert_eq!(
            changed(|v| v["cards"][2]["formula"]["expression"]["right"]["note"] = json!("x"))
                .as_deref(),
            Some("card 3, formula.expression")
        );
        assert_eq!(
            changed(|v| v["cards"][2]["formula"]["color"] = json!("x")).as_deref(),
            Some("card 3, formula")
        );
    }

    #[test]
    fn refuses_wrong_types_and_missing_fields() {
        assert_eq!(error(json!([])).as_deref(), Some("layout"));
        assert_eq!(error(json!({ "cards": [] })).as_deref(), Some("layout"));
        assert_eq!(
            error(json!({ "schema_version": "1", "cards": [] })).as_deref(),
            Some("schema_version")
        );
        assert_eq!(
            error(json!({ "schema_version": 2, "cards": [] })).as_deref(),
            Some("schema_version")
        );
        assert_eq!(
            error(json!({ "schema_version": 1, "cards": {} })).as_deref(),
            Some("cards")
        );
        assert_eq!(
            changed(|v| v["cards"][0]["x"] = json!(1.5)).as_deref(),
            Some("card 1, x")
        );
        assert_eq!(
            changed(|v| v["cards"][0]["w"] = json!("3")).as_deref(),
            Some("card 1, w")
        );
        assert_eq!(
            changed(|v| v["cards"][0]["id"] = json!("abc")).as_deref(),
            Some("card 1, id")
        );
        assert_eq!(
            changed(|v| v["cards"][0]["type"] = json!("table")).as_deref(),
            Some("card 1, type")
        );
        assert_eq!(
            changed(|v| v["cards"][0]["title"] = json!(5)).as_deref(),
            Some("card 1, title")
        );
        assert_eq!(
            changed(|v| {
                v["cards"][0].as_object_mut().unwrap().remove("metrics");
            })
            .as_deref(),
            Some("card 1")
        );
        assert_eq!(
            changed(|v| v["cards"][0]["metrics"][0]["product_id"] = json!("x")).as_deref(),
            Some("card 1, metrics[0]")
        );
        assert_eq!(
            changed(|v| v["cards"][1]["metrics"][0]["per"] = json!("company")).as_deref(),
            Some("card 2, metrics[0]")
        );
        assert_eq!(
            changed(|v| v["cards"][2]["formula"]["format"] = json!("usd")).as_deref(),
            Some("card 3, formula.format")
        );
        assert_eq!(
            changed(|v| v["cards"][2]["formula"]["expression"]["right"]["const"] = json!(2.5))
                .as_deref(),
            Some("card 3, formula.expression")
        );
        assert_eq!(
            changed(|v| v["cards"][2]["formula"]["expression"]["op"] = json!("pow")).as_deref(),
            Some("card 3, formula.expression")
        );
        assert_eq!(
            changed(
                |v| v["cards"][2]["formula"]["expression"]["left"]["metric"]["per"] =
                    json!("product")
            )
            .as_deref(),
            Some("card 3, formula.expression")
        );
    }

    #[test]
    fn a_very_deep_expression_stops_at_the_depth_limit() {
        let mut expression = json!({ "const": "1" });
        for _ in 0..100 {
            expression = json!({ "op": "add", "left": expression, "right": { "const": "1" } });
        }
        assert_eq!(
            changed(|v| v["cards"][2]["formula"]["expression"] = expression).as_deref(),
            Some("card 3, formula.expression")
        );
    }

    #[test]
    fn domain_limits_apply_after_the_shape() {
        assert_eq!(
            changed(|v| v["cards"][0]["w"] = json!(13)).as_deref(),
            Some("card 1, w")
        );
        assert_eq!(
            changed(|v| v["cards"][0]["title"] = json!("x".repeat(61))).as_deref(),
            Some("card 1, title")
        );
        assert_eq!(
            changed(|v| v["cards"][1]["id"] = v["cards"][0]["id"].clone()).as_deref(),
            Some("card 2, id")
        );
    }
}

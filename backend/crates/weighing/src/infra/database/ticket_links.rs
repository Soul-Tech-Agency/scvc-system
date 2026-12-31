use serde_json::{Value, json};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::ticket_link::{TicketLink, TicketLinkDetail};

fn detail_json(detail: &TicketLinkDetail) -> Value {
    let mut value = json!({
        "contract_id": detail.contract_id,
        "contract_number": detail.contract_number,
        "fixation_ids": detail.fixation_ids,
        "title_id": detail.title_id,
        "title_role": detail.title_role.map(|role| role.as_str()),
        "title_amount_cents": detail.title_amount_cents,
        "title_settled_cents": detail.title_settled_cents,
        "number": detail.number,
        "series": detail.series,
        "status": detail.status,
    });
    if let Some(advance) = detail.title_advance_cents {
        value["title_advance_cents"] = json!(advance);
    }
    value
}

pub fn links_json(links: &[TicketLink]) -> Value {
    Value::Array(
        links
            .iter()
            .map(|link| {
                json!({
                    "kind": link.kind.as_str(),
                    "reference": link.reference,
                    "record_id": link.record_id,
                    "detail": link.detail.as_ref().map(detail_json),
                })
            })
            .collect(),
    )
}

fn text(value: &Value, field: &str) -> Option<String> {
    value[field].as_str().map(str::to_string)
}

fn id(value: &Value, field: &str) -> Option<Uuid> {
    value[field].as_str().and_then(|text| text.parse().ok())
}

fn detail_from(value: &Value) -> Result<Option<TicketLinkDetail>, DomainError> {
    if !value.is_object() {
        return Ok(None);
    }
    Ok(Some(TicketLinkDetail {
        contract_id: id(value, "contract_id"),
        contract_number: text(value, "contract_number"),
        fixation_ids: value["fixation_ids"]
            .as_array()
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| id.as_str().and_then(|text| text.parse().ok()))
                    .collect()
            })
            .unwrap_or_default(),
        title_id: id(value, "title_id"),
        title_role: value["title_role"].as_str().map(str::parse).transpose()?,
        title_amount_cents: value["title_amount_cents"].as_i64(),
        title_settled_cents: value["title_settled_cents"].as_i64(),
        title_advance_cents: value["title_advance_cents"].as_i64(),
        number: text(value, "number"),
        series: text(value, "series"),
        status: text(value, "status"),
    }))
}

pub fn links_from_json(value: &Value) -> Result<Vec<TicketLink>, DomainError> {
    value
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|link| {
            Ok(TicketLink {
                kind: link["kind"].as_str().unwrap_or_default().parse()?,
                reference: text(link, "reference"),
                record_id: id(link, "record_id"),
                detail: detail_from(&link["detail"])?,
                allocated: false,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::ticket_link::{TicketLinkKind, TitleRole};

    #[test]
    fn links_read_back_as_written() {
        let links = vec![
            TicketLink {
                kind: TicketLinkKind::Sale,
                reference: Some("CT-7".to_string()),
                record_id: Some(Uuid::now_v7()),
                detail: Some(TicketLinkDetail {
                    contract_id: Some(Uuid::now_v7()),
                    contract_number: Some("CT-7".to_string()),
                    fixation_ids: vec![Uuid::now_v7()],
                    title_id: Some(Uuid::now_v7()),
                    title_role: Some(TitleRole::SaleReceivable),
                    title_amount_cents: Some(150_000),
                    title_settled_cents: Some(90_000),
                    title_advance_cents: Some(40_000),
                    ..TicketLinkDetail::default()
                }),
                allocated: false,
            },
            TicketLink {
                kind: TicketLinkKind::Freight,
                reference: None,
                record_id: None,
                detail: None,
                allocated: false,
            },
        ];

        assert_eq!(links_from_json(&links_json(&links)).unwrap(), links);
        assert!(links_from_json(&json!([])).unwrap().is_empty());
        assert!(links_from_json(&json!([{ "kind": "gift" }])).is_err());
    }
}

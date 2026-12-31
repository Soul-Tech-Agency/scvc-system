mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;

use common::{brt, open, scale_id, ticket};
use scale_core::answer::{ApiAnswer, DOCUMENTED_STATUSES, KNOWN_CODES, Outcome, classify};
use scale_core::body::{self, content, event_id, fingerprint, request_body};
use scale_core::{Code, Direction, Participant, PartnerType, open_list};
use serde_json::{Value, json};

fn openapi() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../backend/openapi.json");
    let raw =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&raw).unwrap()
}

fn register_ticket_validator(doc: &Value) -> jsonschema::Validator {
    validator_of(doc, "RegisterTicketBody")
}

fn validator_of(doc: &Value, name: &str) -> jsonschema::Validator {
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$ref": format!("#/components/schemas/{name}"),
        "components": doc["components"].clone(),
    });
    jsonschema::options()
        .should_validate_formats(true)
        .build(&schema)
        .unwrap()
}

fn assert_valid(validator: &jsonschema::Validator, body: &Value) {
    let errors: Vec<String> = validator
        .iter_errors(body)
        .map(|e| format!("{e} at {}", e.instance_path()))
        .collect();
    assert!(
        errors.is_empty(),
        "body breaks the contract: {errors:?}\n{body:#}"
    );
}

fn assert_known_properties(doc: &Value, body: &Value) {
    let schemas = &doc["components"]["schemas"];
    let props = |name: &str| -> BTreeSet<String> {
        schemas[name]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    };
    let top = props("RegisterTicketBody");
    for key in body.as_object().unwrap().keys() {
        assert!(
            top.contains(key),
            "property {key} is not in RegisterTicketBody"
        );
    }
    let nested = [
        ("discounts", "ImportedDiscountBody"),
        ("participants", "ImportedParticipantBody"),
    ];
    for (field, schema) in nested {
        let allowed = props(schema);
        for item in body[field].as_array().into_iter().flatten() {
            for key in item.as_object().unwrap().keys() {
                assert!(allowed.contains(key), "{field}.{key} is not in {schema}");
            }
        }
    }
    if let Some(product) = body["product"].as_object() {
        let allowed = props("ImportedCodeBody");
        for key in product.keys() {
            assert!(
                allowed.contains(key),
                "product.{key} is not in ImportedCodeBody"
            );
        }
    }
}

#[test]
fn full_inbound_body_matches_register_ticket_body() {
    let doc = openapi();
    let validator = register_ticket_validator(&doc);
    let mut t = ticket(9001, brt(2026, 10, 13, 14, 55));
    t.trailer_plates = vec!["DEF4G56".into(), " ".into()];
    t.third_party = true;
    t.participants.push(Participant {
        partner_type: PartnerType::Customer,
        external_id: "22".into(),
        name: None,
    });
    let fp = fingerprint(&t);
    let body = request_body(&content(&t), scale_id(), &event_id("bj", "9001", 1, &fp));
    assert_valid(&validator, &body);
    assert_known_properties(&doc, &body);
    assert_eq!(body["direction"], "inbound");
    assert_eq!(body["first_weighing_at"], "2026-10-13T14:20:00-03:00");
    assert_eq!(body["second_weighing_at"], "2026-10-13T14:55:00-03:00");
    assert_eq!(body["discounts"][0]["weight_kg"], "857.5");
    assert_eq!(body["discounts"][0]["discount_percentage"], "2.5");
    assert_eq!(body["discounts"][0]["measured_value"], "18");
    assert_eq!(body["trailer_plates"], json!(["DEF4G56"]));
    assert_eq!(
        body["participants"][1],
        json!({"partner_type": "customer", "external_id": "22"})
    );
    assert_eq!(body["third_party"], true);
    assert_eq!(body["scale_id"], common::SCALE_ID);
}

#[test]
fn minimal_outbound_body_matches_register_ticket_body() {
    let doc = openapi();
    let validator = register_ticket_validator(&doc);
    let mut t = ticket(9002, brt(2026, 10, 13, 9, 0));
    t.direction = Direction::Outbound;
    t.discounts.clear();
    t.participants.clear();
    t.product = None;
    t.tractor_plate = Some("  ".into());
    let body = request_body(&content(&t), scale_id(), "bj:9002:1:0123456789abcdef");
    assert_valid(&validator, &body);
    assert_known_properties(&doc, &body);
    let keys: BTreeSet<&str> = body
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let required: BTreeSet<&str> = doc["components"]["schemas"]["RegisterTicketBody"]["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .chain(["event_id"])
        .collect();
    assert_eq!(keys, required);
}

#[test]
fn the_open_list_matches_its_body_and_its_route() {
    let doc = openapi();
    let body = open_list::body(&[open(1)]);
    assert_valid(&validator_of(&doc, "ReportOpenTicketsBody"), &body);
    let known = doc["components"]["schemas"]["OpenTicketBody"]["properties"]
        .as_object()
        .unwrap();
    for key in body["tickets"][0].as_object().unwrap().keys() {
        assert!(known.contains_key(key), "{key} is not in OpenTicketBody");
    }
    assert!(doc["paths"]["/scales/{id}/open-tickets"]["put"].is_object());
}

#[test]
fn blank_codes_are_left_out() {
    let mut t = ticket(1, brt(2026, 10, 13, 9, 0));
    t.product = Some(Code {
        external_id: " ".into(),
        name: Some("SOJA".into()),
    });
    t.participants[0].external_id = String::new();
    let body = content(&t);
    assert!(body.get("product").is_none());
    assert!(body.get("participants").is_none());
}

#[test]
fn event_id_fits_the_contract() {
    let t = ticket(9001, brt(2026, 10, 13, 14, 55));
    let fp = fingerprint(&t);
    let id = event_id("bj", "9001", 2, &fp);
    assert_eq!(id, format!("bj:9001:2:{}", &fp.as_str()[..16]));
    let long = "x".repeat(400);
    let hashed = event_id("bj", &long, 1, &fp);
    assert!(hashed.chars().count() <= body::MAX_EVENT_ID_LEN);
    assert_ne!(hashed, event_id("bj", &"y".repeat(400), 1, &fp));
}

#[test]
fn fingerprint_ignores_scale_id_and_event_id_and_follows_content() {
    let t = ticket(9001, brt(2026, 10, 13, 14, 55));
    let a = fingerprint(&t);
    assert_eq!(a, fingerprint(&t.clone()));
    let mut edited = t.clone();
    edited.discounts[0].weight_kg = rust_decimal::Decimal::new(8576, 1);
    assert_ne!(a, fingerprint(&edited));
    let mut same = t.clone();
    same.discounts[0].weight_kg = rust_decimal::Decimal::new(857500, 3);
    assert_eq!(
        a,
        fingerprint(&same),
        "trailing zeros do not change the content"
    );
    let mut renamed = t.clone();
    renamed.participants[0].name = Some("Outro".into());
    assert_ne!(a, fingerprint(&renamed));
}

#[test]
fn canonical_json_sorts_keys_without_spaces() {
    let v = json!({"b": 1, "a": {"d": [1, {"z": true, "y": null}], "c": "x"}});
    assert_eq!(
        body::canonical_json(&v),
        r#"{"a":{"c":"x","d":[1,{"y":null,"z":true}]},"b":1}"#
    );
}

#[test]
fn every_documented_answer_of_post_tickets_has_an_action() {
    let doc = openapi();
    let responses = doc["paths"]["/tickets"]["post"]["responses"]
        .as_object()
        .unwrap();
    for status in responses.keys() {
        let status: u16 = status.parse().unwrap();
        assert!(
            DOCUMENTED_STATUSES.contains(&status),
            "status {status} of POST /tickets has no row in the answers table"
        );
    }
    let mut descriptions = String::new();
    for (status, response) in responses {
        let r = match response.get("$ref").and_then(Value::as_str) {
            Some(path) => &doc["components"]["responses"][path.rsplit('/').next().unwrap()],
            None => response,
        };
        descriptions.push_str(&format!(
            "{status} {}\n",
            r["description"].as_str().unwrap_or_default()
        ));
    }
    let codes: BTreeSet<String> = descriptions
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|c| c.chars().all(|ch| ch.is_ascii_lowercase() || ch == '_'))
        .map(String::from)
        .collect();
    let fields: BTreeSet<String> = doc["components"]["schemas"]["RegisterTicketBody"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    for code in codes.iter().filter(|c| !fields.contains(*c)) {
        if [
            "requested",
            "awaiting_links",
            "skipped",
            "posted",
            "reversal_requested",
            "scale_change",
            "field",
        ]
        .contains(&code.as_str())
        {
            continue;
        }
        assert!(
            KNOWN_CODES.contains(&code.as_str()),
            "error code {code} of POST /tickets is not handled"
        );
    }
    for code in [
        "ticket_conflict",
        "ticket_in_stock",
        "event_id_reused",
        "conflict",
        "invalid",
        "not_found",
        "forbidden",
        "unauthenticated",
        "timeout",
    ] {
        assert!(
            codes.contains(code),
            "the spec no longer documents {code}; review the answers table"
        );
    }
}

#[test]
fn answers_table() {
    let a = |status: u16, code: Option<&str>| {
        let mut x = ApiAnswer::status(status);
        x.code = code.map(String::from);
        classify(&x)
    };
    use scale_core::answer::PauseCause::*;
    assert_eq!(a(201, None), Outcome::Done);
    assert_eq!(a(200, None), Outcome::Done);
    assert_eq!(a(409, Some("ticket_in_stock")), Outcome::Blocked);
    assert_eq!(a(409, Some("ticket_conflict")), Outcome::Failed);
    assert_eq!(a(409, Some("event_id_reused")), Outcome::Failed);
    assert_eq!(a(409, Some("conflict")), Outcome::RetryItem);
    assert_eq!(a(422, Some("invalid")), Outcome::Failed);
    assert_eq!(a(400, Some("bad_request")), Outcome::Failed);
    assert_eq!(
        a(401, Some("unauthenticated")),
        Outcome::PauseQueue(KeyRejected)
    );
    assert_eq!(a(403, Some("forbidden")), Outcome::PauseQueue(KeyForbidden));
    assert_eq!(
        a(404, Some("not_found")),
        Outcome::PauseQueue(ScaleNotFound)
    );
    assert_eq!(a(404, None), Outcome::ServerError);
    assert_eq!(a(404, Some("route_not_found")), Outcome::ServerError);
    assert_eq!(a(429, None), Outcome::PauseQueue(RateLimited));
    assert_eq!(a(500, Some("internal")), Outcome::Offline);
    assert_eq!(a(503, Some("timeout")), Outcome::Offline);
    assert_eq!(a(502, None), Outcome::Offline);
}

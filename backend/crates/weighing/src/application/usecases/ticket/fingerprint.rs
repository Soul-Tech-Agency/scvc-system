use std::fmt::Write;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use sha2::{Digest, Sha256};
use shared_kernel::value_objects::PartnerType;
use uuid::Uuid;

use crate::enterprise::entities::{Ticket, TicketDraft};
use crate::enterprise::value_objects::{Direction, Plate};

#[derive(Serialize)]
struct Canonical<'a> {
    scale_id: Uuid,
    external_id: &'a str,
    scale_code: &'a str,
    direction: &'static str,
    tare_weight_kg: i32,
    gross_weight_kg: i32,
    first_weighing_at: String,
    second_weighing_at: String,
    tractor_plate: Option<&'a str>,
    trailer_plates: Vec<&'a str>,
    product: Option<CanonicalProduct<'a>>,
    participants: Vec<CanonicalParticipant<'a>>,
    discounts: Vec<CanonicalDiscount<'a>>,
    third_party: bool,
}

#[derive(Serialize)]
struct CanonicalProduct<'a> {
    external_id: &'a str,
    name: &'a str,
}

#[derive(Serialize)]
struct CanonicalParticipant<'a> {
    partner_type: &'static str,
    external_id: &'a str,
    name: &'a str,
}

#[derive(Serialize)]
struct CanonicalDiscount<'a> {
    external_id: &'a str,
    name: &'a str,
    measured_value: Option<String>,
    discount_percentage: Option<String>,
    weight_kg: i32,
}

struct Header<'a> {
    scale_id: Uuid,
    external_id: &'a str,
    scale_code: &'a str,
    direction: Direction,
    tare_weight_kg: i32,
    gross_weight_kg: i32,
    first_weighing_at: DateTime<Utc>,
    second_weighing_at: DateTime<Utc>,
    tractor_plate: Option<&'a Plate>,
    trailer_plates: &'a [Plate],
    third_party: bool,
}

fn time(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn decimal(value: Option<Decimal>) -> Option<String> {
    value.map(|v| v.normalize().to_string())
}

fn digest(
    header: Header<'_>,
    product: Option<CanonicalProduct<'_>>,
    mut participants: Vec<CanonicalParticipant<'_>>,
    mut discounts: Vec<CanonicalDiscount<'_>>,
) -> String {
    participants.sort_by(|a, b| a.partner_type.cmp(b.partner_type));
    discounts.sort_by(|a, b| a.external_id.cmp(b.external_id));
    let canonical = Canonical {
        scale_id: header.scale_id,
        external_id: header.external_id,
        scale_code: header.scale_code,
        direction: header.direction.as_str(),
        tare_weight_kg: header.tare_weight_kg,
        gross_weight_kg: header.gross_weight_kg,
        first_weighing_at: time(header.first_weighing_at),
        second_weighing_at: time(header.second_weighing_at),
        tractor_plate: header.tractor_plate.map(Plate::as_str),
        trailer_plates: header.trailer_plates.iter().map(Plate::as_str).collect(),
        product,
        participants,
        discounts,
        third_party: header.third_party,
    };
    let json = serde_json::to_string(&canonical).unwrap_or_default();
    Sha256::digest(json.as_bytes())
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

fn participant<'a>(
    partner_type: PartnerType,
    external_id: &'a str,
    name: &'a str,
) -> CanonicalParticipant<'a> {
    CanonicalParticipant {
        partner_type: partner_type.as_str(),
        external_id,
        name,
    }
}

pub(crate) fn of_draft(draft: &TicketDraft) -> String {
    digest(
        Header {
            scale_id: draft.scale_id(),
            external_id: draft.external_id(),
            scale_code: draft.scale_code(),
            direction: draft.direction(),
            tare_weight_kg: draft.tare_weight_kg(),
            gross_weight_kg: draft.gross_weight_kg(),
            first_weighing_at: draft.first_weighing_at(),
            second_weighing_at: draft.second_weighing_at(),
            tractor_plate: draft.tractor_plate(),
            trailer_plates: draft.trailer_plates(),
            third_party: draft.third_party(),
        },
        draft.product().map(|p| CanonicalProduct {
            external_id: &p.external_id,
            name: &p.name,
        }),
        draft
            .participants()
            .iter()
            .map(|p| participant(p.partner_type, &p.external_id, &p.name))
            .collect(),
        draft
            .discounts()
            .iter()
            .map(|d| CanonicalDiscount {
                external_id: &d.external_id,
                name: &d.name,
                measured_value: decimal(d.measured_value),
                discount_percentage: decimal(d.discount_percentage),
                weight_kg: d.weight_kg,
            })
            .collect(),
    )
}

pub(crate) fn of_ticket(ticket: &Ticket) -> String {
    digest(
        Header {
            scale_id: ticket.scale_id(),
            external_id: ticket.external_id(),
            scale_code: ticket.scale_code(),
            direction: ticket.direction(),
            tare_weight_kg: ticket.tare_weight_kg(),
            gross_weight_kg: ticket.gross_weight_kg(),
            first_weighing_at: ticket.first_weighing_at(),
            second_weighing_at: ticket.second_weighing_at(),
            tractor_plate: ticket.tractor_plate(),
            trailer_plates: ticket.trailer_plates(),
            third_party: ticket.third_party(),
        },
        ticket.product().map(|p| CanonicalProduct {
            external_id: &p.external_id,
            name: &p.name,
        }),
        ticket
            .participants()
            .iter()
            .map(|p| participant(p.partner_type, &p.external_id, &p.name))
            .collect(),
        ticket
            .discounts()
            .iter()
            .map(|d| CanonicalDiscount {
                external_id: &d.external_id,
                name: &d.name,
                measured_value: decimal(d.measured_value),
                discount_percentage: decimal(d.discount_percentage),
                weight_kg: d.weight_kg,
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::enterprise::entities::ticket::tests::{decimal as dec, fields, resolve};
    use crate::enterprise::entities::{ParticipantCode, TicketFields};

    fn draft(fields: TicketFields) -> TicketDraft {
        TicketDraft::new(fields).unwrap()
    }

    #[test]
    fn hashes_the_canonical_json_with_the_fixed_field_order() {
        let scale_id = Uuid::parse_str("0194a1c2-0000-7000-8000-000000000001").unwrap();
        let mut fields = fields(Uuid::now_v7(), scale_id);
        fields.participants.truncate(1);
        let expected_json = concat!(
            r#"{"scale_id":"0194a1c2-0000-7000-8000-000000000001","external_id":"900","scale_code":"A-1","#,
            r#""direction":"inbound","tare_weight_kg":15000,"gross_weight_kg":48000,"#,
            r#""first_weighing_at":"2026-10-13T17:20:00Z","second_weighing_at":"2026-10-13T18:05:00Z","#,
            r#""tractor_plate":"ABC1D23","trailer_plates":["XYZ9K87"],"#,
            r#""product":{"external_id":"12","name":"MILHO"},"#,
            r#""participants":[{"partner_type":"producer","external_id":"15","name":"MARCO"}],"#,
            r#""discounts":[{"external_id":"1","name":"UMIDADE","measured_value":"18","discount_percentage":"4.5","weight_kg":1485}],"#,
            r#""third_party":false}"#
        );
        let expected = Sha256::digest(expected_json.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();

        assert_eq!(of_draft(&draft(fields)), expected);
        assert_eq!(expected.len(), 64);
    }

    #[test]
    fn ignores_order_sub_seconds_trailing_zeros_spaces_and_plate_format() {
        let (company, scale) = (Uuid::now_v7(), Uuid::now_v7());
        let base = fields(company, scale);
        let mut same = fields(company, scale);
        same.participants.reverse();
        same.first_weighing_at += Duration::milliseconds(400);
        same.discounts[0].measured_value = Some(dec("18.000"));
        same.discounts[0].name = " UMIDADE ".into();
        same.tractor_plate = Some("ABC 1D23".into());

        assert_eq!(of_draft(&draft(base)), of_draft(&draft(same)));
    }

    #[test]
    fn changes_with_any_sent_value() {
        let (company, scale) = (Uuid::now_v7(), Uuid::now_v7());
        let base = of_draft(&draft(fields(company, scale)));
        let mut weight = fields(company, scale);
        weight.gross_weight_kg += 1;
        let mut name = fields(company, scale);
        name.participants[0] = ParticipantCode {
            name: "MARCO ANTONIO".into(),
            ..name.participants[0].clone()
        };
        let mut plates = fields(company, scale);
        plates.trailer_plates.clear();

        for changed in [weight, name, plates] {
            assert_ne!(of_draft(&draft(changed)), base);
        }
    }

    #[test]
    fn a_ticket_built_from_a_draft_has_the_same_fingerprint() {
        let draft = draft(fields(Uuid::now_v7(), Uuid::now_v7()));

        assert_eq!(of_ticket(&resolve(&draft)), of_draft(&draft));
    }
}

use chrono::{DateTime, TimeDelta, Utc};
use shared_kernel::DomainError;

use super::direction::Direction;
use super::plate::Plate;
use super::text::{EXTERNAL_ID, PARTICIPANT_NAME, PRODUCT_NAME, SCALE_CODE, TextRules};
use super::weights::moment;

/// How long a list its scale stopped reporting is shown and kept: it holds names and plates.
pub const OPEN_TICKET_KEPT_FOR: TimeDelta = TimeDelta::days(2);

const PRODUCT: TextRules = TextRules {
    field: "product_name",
    ..PRODUCT_NAME
};
const PRODUCER: TextRules = TextRules {
    field: "producer_name",
    ..PARTICIPANT_NAME
};
const CUSTOMER: TextRules = TextRules {
    field: "customer_name",
    ..PARTICIPANT_NAME
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OpenTicketSituation {
    Weighing,
    AwaitingFinalWeight,
}

text_enum!(OpenTicketSituation, "situation", "Situação do ticket em andamento inválida.", {
    Weighing => "weighing",
    AwaitingFinalWeight => "awaiting_final_weight",
});

#[derive(Debug, Clone, Default)]
pub struct OpenTicketDraft {
    pub external_id: String,
    pub situation: String,
    pub scale_code: Option<String>,
    pub direction: Option<String>,
    pub product_name: Option<String>,
    pub producer_name: Option<String>,
    pub customer_name: Option<String>,
    pub tractor_plate: Option<String>,
    pub gross_weight_kg: Option<i32>,
    pub tare_weight_kg: Option<i32>,
    pub first_weighing_at: Option<DateTime<Utc>>,
}

/// A truck the scale has not finished: what the scale knows of it so far, only to be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTicket {
    pub external_id: String,
    pub situation: OpenTicketSituation,
    pub scale_code: Option<String>,
    pub direction: Option<Direction>,
    pub product_name: Option<String>,
    pub producer_name: Option<String>,
    pub customer_name: Option<String>,
    pub tractor_plate: Option<String>,
    pub gross_weight_kg: Option<i32>,
    pub tare_weight_kg: Option<i32>,
    pub first_weighing_at: Option<DateTime<Utc>>,
}

fn weighed(weight_kg: Option<i32>) -> Option<i32> {
    weight_kg.filter(|weight_kg| *weight_kg > 0)
}

impl OpenTicket {
    /// A weight of zero is one the scale has not taken yet.
    pub fn new(draft: OpenTicketDraft) -> Result<Self, DomainError> {
        Ok(Self {
            external_id: EXTERNAL_ID.required(&draft.external_id)?,
            situation: draft.situation.parse()?,
            scale_code: SCALE_CODE.optional(draft.scale_code.as_deref())?,
            direction: draft
                .direction
                .as_deref()
                .map(str::parse::<Direction>)
                .transpose()?,
            product_name: PRODUCT.optional(draft.product_name.as_deref())?,
            producer_name: PRODUCER.optional(draft.producer_name.as_deref())?,
            customer_name: CUSTOMER.optional(draft.customer_name.as_deref())?,
            tractor_plate: Plate::parse(
                "tractor_plate",
                draft.tractor_plate.as_deref().unwrap_or_default(),
            )?
            .map(|plate| plate.as_str().to_string()),
            gross_weight_kg: weighed(draft.gross_weight_kg),
            tare_weight_kg: weighed(draft.tare_weight_kg),
            first_weighing_at: draft.first_weighing_at.map(moment),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> OpenTicketDraft {
        OpenTicketDraft {
            external_id: " 9001 ".to_string(),
            situation: "weighing".to_string(),
            ..OpenTicketDraft::default()
        }
    }

    fn field_of(draft: OpenTicketDraft) -> &'static str {
        match OpenTicket::new(draft) {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected an invalid ticket, got {other:?}"),
        }
    }

    #[test]
    fn every_situation_reads_back_as_itself() {
        for situation in OpenTicketSituation::ALL {
            assert_eq!(
                situation.as_str().parse::<OpenTicketSituation>().unwrap(),
                *situation
            );
        }
    }

    #[test]
    fn needs_only_its_id_and_its_situation() {
        let ticket = OpenTicket::new(draft()).unwrap();

        assert_eq!(ticket.external_id, "9001");
        assert_eq!(ticket.situation, OpenTicketSituation::Weighing);
        assert_eq!(ticket.direction, None);
        assert_eq!(ticket.gross_weight_kg, None);
    }

    #[test]
    fn a_weight_of_zero_and_a_blank_text_are_not_there_yet() {
        let ticket = OpenTicket::new(OpenTicketDraft {
            product_name: Some("  ".to_string()),
            tractor_plate: Some("abc-1d23".to_string()),
            gross_weight_kg: Some(33_000),
            tare_weight_kg: Some(0),
            ..draft()
        })
        .unwrap();

        assert_eq!(ticket.product_name, None);
        assert_eq!(ticket.tractor_plate.as_deref(), Some("ABC1D23"));
        assert_eq!(ticket.gross_weight_kg, Some(33_000));
        assert_eq!(ticket.tare_weight_kg, None);
    }

    #[test]
    fn refuses_a_blank_id_and_unknown_words() {
        assert_eq!(
            field_of(OpenTicketDraft {
                external_id: " ".to_string(),
                ..draft()
            }),
            "external_id"
        );
        assert_eq!(
            field_of(OpenTicketDraft {
                situation: "finished".to_string(),
                ..draft()
            }),
            "situation"
        );
        assert_eq!(
            field_of(OpenTicketDraft {
                direction: Some("entrada".to_string()),
                ..draft()
            }),
            "direction"
        );
        assert_eq!(
            field_of(OpenTicketDraft {
                producer_name: Some("a".repeat(201)),
                ..draft()
            }),
            "producer_name"
        );
    }
}

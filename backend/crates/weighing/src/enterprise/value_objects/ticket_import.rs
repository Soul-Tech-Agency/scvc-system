use std::collections::HashSet;

use chrono::{DateTime, SecondsFormat, Utc};
use rust_decimal::Decimal;
use sha2::{Digest, Sha256};
use shared_kernel::DomainError;
use shared_kernel::value_objects::PartnerType;
use uuid::Uuid;

use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::discount_values::{
    DiscountPercentage, DiscountWeight, MeasuredValue, weight_field,
};
use crate::enterprise::value_objects::plate::Plate;
use crate::enterprise::value_objects::text::{
    DISCOUNT_CODE, DISCOUNT_NAME, EXTERNAL_ID, PARTICIPANT_CODE, PARTICIPANT_NAME, PRODUCT_CODE,
    PRODUCT_NAME, SCALE_CODE, TextRules,
};
use crate::enterprise::value_objects::weights::{
    check_discount_total, check_weighings, check_weights, moment, repeated_discount,
    repeated_participant,
};

pub struct ImportDraft {
    pub scale_id: Uuid,
    pub external_id: String,
    pub scale_code: String,
    pub direction: Direction,
    pub tare_weight_kg: i32,
    pub gross_weight_kg: i32,
    pub first_weighing_at: DateTime<Utc>,
    pub second_weighing_at: DateTime<Utc>,
    pub tractor_plate: Option<String>,
    pub trailer_plates: Vec<String>,
    pub product: Option<CodeDraft>,
    pub participants: Vec<ParticipantDraft>,
    pub discounts: Vec<DiscountDraft>,
    pub third_party: bool,
}

pub struct CodeDraft {
    pub external_id: String,
    pub name: String,
}

pub struct ParticipantDraft {
    pub partner_type: PartnerType,
    pub external_id: String,
    pub name: String,
}

pub struct DiscountDraft {
    pub external_id: String,
    pub name: String,
    pub measured_value: Option<Decimal>,
    pub discount_percentage: Option<Decimal>,
    pub weight_kg: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedCode {
    external_id: String,
    name: Option<String>,
}

impl ImportedCode {
    pub fn external_id(&self) -> &str {
        &self.external_id
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedParticipant {
    partner_type: PartnerType,
    external_id: String,
    name: Option<String>,
}

impl ImportedParticipant {
    pub fn partner_type(&self) -> PartnerType {
        self.partner_type
    }

    pub fn external_id(&self) -> &str {
        &self.external_id
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedDiscount {
    external_id: String,
    name: Option<String>,
    measured_value: Option<MeasuredValue>,
    discount_percentage: Option<DiscountPercentage>,
    weight: DiscountWeight,
}

impl ImportedDiscount {
    pub fn external_id(&self) -> &str {
        &self.external_id
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn measured_value(&self) -> Option<MeasuredValue> {
        self.measured_value
    }

    pub fn discount_percentage(&self) -> Option<DiscountPercentage> {
        self.discount_percentage
    }

    pub fn weight(&self) -> DiscountWeight {
        self.weight
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketImport {
    scale_id: Uuid,
    external_id: String,
    scale_code: String,
    direction: Direction,
    tare_weight_kg: i32,
    gross_weight_kg: i32,
    first_weighing_at: DateTime<Utc>,
    second_weighing_at: DateTime<Utc>,
    tractor_plate: Option<Plate>,
    trailer_plates: Vec<Plate>,
    product: Option<ImportedCode>,
    participants: Vec<ImportedParticipant>,
    discounts: Vec<ImportedDiscount>,
    third_party: bool,
}

fn coded(
    code_rules: &TextRules,
    name_rules: &TextRules,
    external_id: &str,
    name: &str,
) -> Result<Option<(String, Option<String>)>, DomainError> {
    let Some(external_id) = code_rules.optional(Some(external_id))? else {
        return Ok(None);
    };
    Ok(Some((external_id, name_rules.optional(Some(name))?)))
}

impl TicketImport {
    pub fn new(draft: ImportDraft) -> Result<Self, DomainError> {
        let external_id = EXTERNAL_ID.required(&draft.external_id)?;
        let scale_code = SCALE_CODE.required(&draft.scale_code)?;
        check_weights(draft.tare_weight_kg, draft.gross_weight_kg)?;
        let first_weighing_at = moment(draft.first_weighing_at);
        let second_weighing_at = moment(draft.second_weighing_at);
        check_weighings(first_weighing_at, second_weighing_at)?;
        let tractor_plate = match draft.tractor_plate.as_deref() {
            Some(plate) => Plate::parse("tractor_plate", plate)?,
            None => None,
        };
        let mut trailer_plates = Vec::new();
        for plate in &draft.trailer_plates {
            trailer_plates.extend(Plate::parse("trailer_plates", plate)?);
        }
        let product = match &draft.product {
            Some(product) => coded(
                &PRODUCT_CODE,
                &PRODUCT_NAME,
                &product.external_id,
                &product.name,
            )?
            .map(|(external_id, name)| ImportedCode { external_id, name }),
            None => None,
        };

        let mut participants = Vec::new();
        let mut types = HashSet::new();
        for participant in &draft.participants {
            if matches!(
                participant.partner_type,
                PartnerType::Broker | PartnerType::Employee | PartnerType::Supplier
            ) {
                return Err(DomainError::Invalid {
                    field: "partner_type",
                    message: "Tipo de parceiro inválido.".to_string(),
                });
            }
            let Some((external_id, name)) = coded(
                &PARTICIPANT_CODE,
                &PARTICIPANT_NAME,
                &participant.external_id,
                &participant.name,
            )?
            else {
                continue;
            };
            if !types.insert(participant.partner_type) {
                return Err(repeated_participant());
            }
            participants.push(ImportedParticipant {
                partner_type: participant.partner_type,
                external_id,
                name,
            });
        }

        let mut discounts = Vec::new();
        let mut codes = HashSet::new();
        for (index, discount) in draft.discounts.iter().enumerate() {
            let Some((external_id, name)) = coded(
                &DISCOUNT_CODE,
                &DISCOUNT_NAME,
                &discount.external_id,
                &discount.name,
            )?
            else {
                continue;
            };
            if !codes.insert(external_id.clone()) {
                return Err(repeated_discount());
            }
            let weight = DiscountWeight::from_kg(discount.weight_kg, weight_field(index))?;
            discounts.push(ImportedDiscount {
                external_id,
                name,
                measured_value: discount
                    .measured_value
                    .map(MeasuredValue::new)
                    .transpose()?,
                discount_percentage: discount
                    .discount_percentage
                    .map(DiscountPercentage::new)
                    .transpose()?,
                weight,
            });
        }
        check_discount_total(
            draft.gross_weight_kg - draft.tare_weight_kg,
            discounts.iter().fold(0, |total: i64, discount| {
                total.saturating_add(discount.weight.grams())
            }),
        )?;

        Ok(Self {
            scale_id: draft.scale_id,
            external_id,
            scale_code,
            direction: draft.direction,
            tare_weight_kg: draft.tare_weight_kg,
            gross_weight_kg: draft.gross_weight_kg,
            first_weighing_at,
            second_weighing_at,
            tractor_plate,
            trailer_plates,
            product,
            participants,
            discounts,
            third_party: draft.third_party,
        })
    }

    pub fn scale_id(&self) -> Uuid {
        self.scale_id
    }

    pub fn external_id(&self) -> &str {
        &self.external_id
    }

    pub fn scale_code(&self) -> &str {
        &self.scale_code
    }

    pub fn direction(&self) -> Direction {
        self.direction
    }

    pub fn tare_weight_kg(&self) -> i32 {
        self.tare_weight_kg
    }

    pub fn gross_weight_kg(&self) -> i32 {
        self.gross_weight_kg
    }

    pub fn first_weighing_at(&self) -> DateTime<Utc> {
        self.first_weighing_at
    }

    pub fn second_weighing_at(&self) -> DateTime<Utc> {
        self.second_weighing_at
    }

    pub fn tractor_plate(&self) -> Option<&Plate> {
        self.tractor_plate.as_ref()
    }

    pub fn trailer_plates(&self) -> &[Plate] {
        &self.trailer_plates
    }

    pub fn product(&self) -> Option<&ImportedCode> {
        self.product.as_ref()
    }

    pub fn participants(&self) -> &[ImportedParticipant] {
        &self.participants
    }

    pub fn participant(&self, partner_type: PartnerType) -> Option<&ImportedParticipant> {
        self.participants
            .iter()
            .find(|participant| participant.partner_type == partner_type)
    }

    pub fn discounts(&self) -> &[ImportedDiscount] {
        &self.discounts
    }

    /// The same version with this driver and this carrier.
    pub fn with_transport(
        &self,
        driver: Option<&ImportedParticipant>,
        carrier: Option<&ImportedParticipant>,
    ) -> Self {
        let mut import = self.clone();
        import.participants.retain(|participant| {
            !matches!(
                participant.partner_type,
                PartnerType::Driver | PartnerType::Carrier
            )
        });
        import
            .participants
            .extend([driver, carrier].into_iter().flatten().cloned());
        import
    }

    pub fn third_party(&self) -> bool {
        self.third_party
    }

    pub fn fingerprint(&self) -> String {
        let mut canon = Canon::default();
        canon.put(&self.scale_id.to_string());
        canon.put(&self.external_id);
        canon.put(&self.scale_code);
        canon.put(self.direction.as_str());
        canon.put(&self.tare_weight_kg.to_string());
        canon.put(&self.gross_weight_kg.to_string());
        canon.put(&instant(self.first_weighing_at));
        canon.put(&instant(self.second_weighing_at));
        canon.put(self.tractor_plate.as_ref().map_or("", Plate::as_str));
        canon.put(&self.trailer_plates.len().to_string());
        for plate in &self.trailer_plates {
            canon.put(plate.as_str());
        }
        match &self.product {
            Some(product) => {
                canon.put("1");
                canon.put(&product.external_id);
                canon.put(product.name.as_deref().unwrap_or_default());
            }
            None => canon.put("0"),
        }
        let mut participants: Vec<&ImportedParticipant> = self.participants.iter().collect();
        participants.sort_by_key(|participant| participant.partner_type.as_str());
        canon.put(&participants.len().to_string());
        for participant in participants {
            canon.put(participant.partner_type.as_str());
            canon.put(&participant.external_id);
            canon.put(participant.name.as_deref().unwrap_or_default());
        }
        let mut discounts: Vec<&ImportedDiscount> = self.discounts.iter().collect();
        discounts.sort_by(|left, right| left.external_id.cmp(&right.external_id));
        canon.put(&discounts.len().to_string());
        for discount in discounts {
            canon.put(&discount.external_id);
            canon.put(discount.name.as_deref().unwrap_or_default());
            canon.put(
                &discount
                    .measured_value
                    .map_or_else(String::new, |value| value.value().to_string()),
            );
            canon.put(
                &discount
                    .discount_percentage
                    .map_or_else(String::new, |value| value.value().to_string()),
            );
            canon.put(&discount.weight.kg().to_string());
        }
        canon.put(if self.third_party { "true" } else { "false" });

        hex::encode(Sha256::digest(canon.0.as_bytes()))
    }
}

fn instant(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Micros, true)
}

#[derive(Default)]
struct Canon(String);

impl Canon {
    fn put(&mut self, value: &str) {
        self.0.push_str(&value.len().to_string());
        self.0.push(':');
        self.0.push_str(value);
        self.0.push(';');
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    pub fn draft() -> ImportDraft {
        ImportDraft {
            scale_id: Uuid::nil(),
            external_id: "9001".to_string(),
            scale_code: "48213".to_string(),
            direction: Direction::Inbound,
            tare_weight_kg: 15_000,
            gross_weight_kg: 33_000,
            first_weighing_at: "2026-10-13T14:20:00-03:00".parse().unwrap(),
            second_weighing_at: "2026-10-13T14:55:00-03:00".parse().unwrap(),
            tractor_plate: Some("abc-1d23".to_string()),
            trailer_plates: vec!["DEF 4G56".to_string(), "  ".to_string()],
            product: Some(CodeDraft {
                external_id: "3".to_string(),
                name: "SOJA".to_string(),
            }),
            participants: vec![
                ParticipantDraft {
                    partner_type: PartnerType::Producer,
                    external_id: "15".to_string(),
                    name: "Magno".to_string(),
                },
                ParticipantDraft {
                    partner_type: PartnerType::Driver,
                    external_id: "7".to_string(),
                    name: "José".to_string(),
                },
            ],
            discounts: vec![
                DiscountDraft {
                    external_id: "1".to_string(),
                    name: "Umidade".to_string(),
                    measured_value: Some(Decimal::from_str("18.000").unwrap()),
                    discount_percentage: Some(Decimal::from_str("3").unwrap()),
                    weight_kg: Decimal::from(540),
                },
                DiscountDraft {
                    external_id: "2".to_string(),
                    name: "Impureza".to_string(),
                    measured_value: None,
                    discount_percentage: None,
                    weight_kg: Decimal::ZERO,
                },
            ],
            third_party: false,
        }
    }

    #[test]
    fn normalizes_plates_and_drops_the_ones_left_empty() {
        let mut draft = draft();
        draft.trailer_plates = vec![
            "DEF 4G56".to_string(),
            "  ".to_string(),
            "gh-i.7j89".to_string(),
            "-.".to_string(),
        ];

        let import = TicketImport::new(draft).unwrap();

        assert_eq!(import.tractor_plate().unwrap().as_str(), "ABC1D23");
        assert_eq!(
            import
                .trailer_plates()
                .iter()
                .map(Plate::as_str)
                .collect::<Vec<_>>(),
            ["DEF4G56", "GHI7J89"]
        );
    }

    #[test]
    fn a_tractor_plate_of_symbols_only_is_absent() {
        let import = TicketImport::new(ImportDraft {
            tractor_plate: Some(" - . ".to_string()),
            ..draft()
        })
        .unwrap();

        assert!(import.tractor_plate().is_none());
    }

    #[test]
    fn only_the_required_fields_are_needed() {
        let import = TicketImport::new(ImportDraft {
            tractor_plate: Some(" ".to_string()),
            trailer_plates: Vec::new(),
            product: Some(CodeDraft {
                external_id: " ".to_string(),
                name: String::new(),
            }),
            participants: Vec::new(),
            discounts: Vec::new(),
            ..draft()
        })
        .unwrap();

        assert!(import.tractor_plate().is_none());
        assert!(import.product().is_none());
    }

    #[test]
    fn an_entry_with_a_code_and_no_name_keeps_its_code() {
        let mut draft = draft();
        draft.product = Some(CodeDraft {
            external_id: "3".to_string(),
            name: " ".to_string(),
        });
        draft.participants[0].name = String::new();
        draft.discounts[0].name = "  ".to_string();

        let import = TicketImport::new(draft).unwrap();

        let product = import.product().unwrap();
        assert_eq!((product.external_id(), product.name()), ("3", None));
        assert_eq!(import.participants()[0].external_id(), "15");
        assert_eq!(import.participants()[0].name(), None);
        assert_eq!(import.discounts()[0].name(), None);
        assert_eq!(import.discounts()[0].weight().grams(), 540_000);
    }

    #[test]
    fn an_entry_with_a_name_and_no_code_is_dropped() {
        let mut draft = draft();
        draft.product = Some(CodeDraft {
            external_id: " ".to_string(),
            name: "SOJA".to_string(),
        });
        draft.participants[0].external_id = String::new();
        draft.discounts[0].external_id = " ".to_string();

        let import = TicketImport::new(draft).unwrap();

        assert!(import.product().is_none());
        assert_eq!(import.participants().len(), 1);
        assert_eq!(import.participants()[0].partner_type(), PartnerType::Driver);
        assert_eq!(import.discounts().len(), 1);
        assert_eq!(import.discounts()[0].external_id(), "2");
    }

    #[test]
    fn a_name_left_blank_changes_the_fingerprint() {
        let named = TicketImport::new(draft()).unwrap().fingerprint();
        let mut unnamed = draft();
        unnamed.participants[0].name = String::new();

        assert_ne!(TicketImport::new(unnamed).unwrap().fingerprint(), named);
    }

    #[test]
    fn rejects_broken_weights_times_and_discounts() {
        let cases = [
            (
                ImportDraft {
                    gross_weight_kg: 14_999,
                    ..draft()
                },
                "gross_weight_kg",
            ),
            (
                ImportDraft {
                    tare_weight_kg: 0,
                    gross_weight_kg: 0,
                    discounts: Vec::new(),
                    ..draft()
                },
                "tare_weight_kg",
            ),
            (
                ImportDraft {
                    second_weighing_at: "2026-10-13T14:19:59-03:00".parse().unwrap(),
                    ..draft()
                },
                "second_weighing_at",
            ),
            (
                ImportDraft {
                    gross_weight_kg: 15_500,
                    ..draft()
                },
                "discounts",
            ),
        ];

        for (draft, field) in cases {
            match TicketImport::new(draft) {
                Err(DomainError::Invalid { field: actual, .. }) => assert_eq!(actual, field),
                other => panic!("expected invalid {field}, got {other:?}"),
            }
        }
    }

    #[test]
    fn rejects_two_participants_of_a_type_and_a_repeated_discount() {
        let mut participants = draft();
        participants.participants.push(ParticipantDraft {
            partner_type: PartnerType::Producer,
            external_id: "87".to_string(),
            name: "Magno Antonio".to_string(),
        });
        let mut discounts = draft();
        discounts.discounts.push(DiscountDraft {
            external_id: "1".to_string(),
            name: "Umidade".to_string(),
            measured_value: None,
            discount_percentage: None,
            weight_kg: Decimal::ZERO,
        });

        assert!(matches!(
            TicketImport::new(participants),
            Err(DomainError::Invalid {
                field: "participants",
                ..
            })
        ));
        assert!(matches!(
            TicketImport::new(discounts),
            Err(DomainError::Invalid {
                field: "discounts",
                ..
            })
        ));
    }

    #[test]
    fn rejects_a_broker_participant_because_scales_have_no_broker_role() {
        for (external_id, name) in [("90", "Valdemar"), ("", "")] {
            let mut broker = draft();
            broker.participants.push(ParticipantDraft {
                partner_type: PartnerType::Broker,
                external_id: external_id.to_string(),
                name: name.to_string(),
            });

            match TicketImport::new(broker) {
                Err(DomainError::Invalid { field, message }) => {
                    assert_eq!(field, "partner_type");
                    assert_eq!(message, "Tipo de parceiro inválido.");
                }
                other => panic!("expected invalid partner_type, got {other:?}"),
            }
        }
    }

    #[test]
    fn rejects_an_employee_or_a_supplier_participant_because_scales_have_neither_role() {
        for partner_type in [PartnerType::Employee, PartnerType::Supplier] {
            for (external_id, name) in [("90", "Valdemar"), ("", "")] {
                let mut ticket = draft();
                ticket.participants.push(ParticipantDraft {
                    partner_type,
                    external_id: external_id.to_string(),
                    name: name.to_string(),
                });

                match TicketImport::new(ticket) {
                    Err(DomainError::Invalid { field, message }) => {
                        assert_eq!(field, "partner_type");
                        assert_eq!(message, "Tipo de parceiro inválido.");
                    }
                    other => {
                        panic!("expected invalid partner_type for {partner_type}, got {other:?}")
                    }
                }
            }
        }
    }

    #[test]
    fn the_fingerprint_is_a_sha256_in_hex_and_ignores_the_order_of_participants_and_discounts() {
        let first = TicketImport::new(draft()).unwrap();
        let mut reordered = draft();
        reordered.participants.reverse();
        reordered.discounts.reverse();
        reordered.first_weighing_at = "2026-10-13T17:20:00Z".parse().unwrap();

        let fingerprint = first.fingerprint();

        assert_eq!(fingerprint.len(), 64);
        assert!(
            fingerprint
                .chars()
                .all(|character| character.is_ascii_hexdigit())
        );
        assert_eq!(
            TicketImport::new(reordered).unwrap().fingerprint(),
            fingerprint
        );
    }

    #[test]
    fn with_the_transport_of_an_older_version_it_is_that_version() {
        let mut before = draft();
        before.participants.pop();
        let before = TicketImport::new(before).unwrap();
        let import = TicketImport::new(draft()).unwrap();
        let driver = import.participant(PartnerType::Driver);

        assert_eq!(
            import.with_transport(None, None).fingerprint(),
            before.fingerprint()
        );
        assert_eq!(
            before.with_transport(driver, None).fingerprint(),
            import.fingerprint()
        );
    }

    #[test]
    fn a_whole_discount_weight_keeps_the_fingerprint_of_a_ticket_sent_before_decimals() {
        let sent_before = "eae2be448085ec490d9e0289cd9b900ed8630e74f20d83116a4e81bc04372068";
        let mut written_with_zeros = draft();
        written_with_zeros.discounts[0].weight_kg = Decimal::from_str("540.000").unwrap();

        assert_eq!(
            TicketImport::new(draft()).unwrap().fingerprint(),
            sent_before
        );
        assert_eq!(
            TicketImport::new(written_with_zeros).unwrap().fingerprint(),
            sent_before
        );
    }

    #[test]
    fn a_fraction_of_a_kilogram_is_part_of_the_fingerprint_without_trailing_zeros() {
        let with_fraction = |text: &str| {
            let mut draft = draft();
            draft.discounts[0].weight_kg = Decimal::from_str(text).unwrap();
            TicketImport::new(draft).unwrap()
        };

        assert_eq!(
            with_fraction("540.5").discounts()[0].weight().grams(),
            540_500
        );
        assert_eq!(
            with_fraction("540.5").fingerprint(),
            with_fraction("540.500").fingerprint()
        );
        assert_ne!(
            with_fraction("540.5").fingerprint(),
            TicketImport::new(draft()).unwrap().fingerprint()
        );
    }

    #[test]
    fn a_discount_weight_with_more_than_three_decimals_or_negative_is_invalid_on_its_entry() {
        for (index, text, field) in [
            (0, "540.55555", "discounts.0.weight_kg"),
            (1, "-1", "discounts.1.weight_kg"),
        ] {
            let mut draft = draft();
            draft.discounts[index].weight_kg = Decimal::from_str(text).unwrap();

            match TicketImport::new(draft) {
                Err(DomainError::Invalid { field: actual, .. }) => assert_eq!(actual, field),
                other => panic!("expected invalid {field}, got {other:?}"),
            }
        }
    }

    #[test]
    fn the_discounts_together_may_reach_the_net_weight_but_not_pass_it_by_a_gram() {
        let with_total = |first: &str, second: &str| {
            let mut draft = draft();
            draft.discounts[0].weight_kg = Decimal::from_str(first).unwrap();
            draft.discounts[1].weight_kg = Decimal::from_str(second).unwrap();
            TicketImport::new(draft)
        };

        assert!(with_total("17999.5", "0.5").is_ok());
        assert!(matches!(
            with_total("17999.5", "0.501"),
            Err(DomainError::Invalid {
                field: "discounts",
                ..
            })
        ));
    }

    #[test]
    fn a_discount_weight_is_kept_in_grams_whatever_zeros_the_scale_wrote() {
        for (text, grams) in [("0.001", 1), ("857.500000", 857_500), ("857.050", 857_050)] {
            let mut draft = draft();
            draft.discounts[0].weight_kg = Decimal::from_str(text).unwrap();

            let import = TicketImport::new(draft).unwrap();

            assert_eq!(import.discounts()[0].weight().grams(), grams, "{text}");
        }
    }

    #[test]
    fn the_fingerprint_changes_with_any_field() {
        let base = TicketImport::new(draft()).unwrap().fingerprint();
        let changed = [
            ImportDraft {
                gross_weight_kg: 33_001,
                ..draft()
            },
            ImportDraft {
                third_party: true,
                ..draft()
            },
            ImportDraft {
                tractor_plate: None,
                ..draft()
            },
            ImportDraft {
                scale_code: "48214".to_string(),
                ..draft()
            },
        ];

        for draft in changed {
            assert_ne!(TicketImport::new(draft).unwrap().fingerprint(), base);
        }
    }
}

use std::collections::HashMap;

use serde_json::Value;
use shared_kernel::print_image::ImagePurpose;
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Detailed, DetailedStatus, PathMessage, UseCaseError};
use uuid::Uuid;

use super::json::{document_definition_json, parse_any_definition, parse_document_definition};
use crate::application::ports::font_coverage::FontCoverage;
use crate::enterprise::services::document_validation::{
    LevelOneRefusal, check_level_one, check_level_two, images_not_found, incomplete_items,
};
use crate::enterprise::value_objects::document_definition::DocumentDefinition;
use crate::enterprise::value_objects::template_limits::TemplateLimits;

pub const PUBLISH_INCOMPLETE: &str = "O modelo tem itens incompletos.";

#[derive(Debug, Clone, Copy)]
pub enum DefinitionRoute<'a> {
    DraftSave {
        stored: Option<&'a DocumentDefinition>,
    },
    BuilderPreview,
    Publish,
}

pub fn invalid_definition(details: Vec<PathMessage>, route: DefinitionRoute<'_>) -> UseCaseError {
    let first = details.first().cloned();
    let message = match route {
        DefinitionRoute::Publish => PUBLISH_INCOMPLETE.to_string(),
        DefinitionRoute::DraftSave { .. } | DefinitionRoute::BuilderPreview => first
            .as_ref()
            .map(|detail| detail.message.clone())
            .unwrap_or_else(|| PUBLISH_INCOMPLETE.to_string()),
    };
    let mut detailed = Detailed::new(DetailedStatus::UnprocessableEntity, "invalid", message)
        .with_details(details);
    if let Some(first) = first {
        detailed = detailed.with_field(first.path);
    }
    detailed.into()
}

pub fn check_document_level_one(
    value: &Value,
    company_kind: CompanyKind,
    route: DefinitionRoute<'_>,
    fonts: &dyn FontCoverage,
) -> Result<DocumentDefinition, UseCaseError> {
    let definition =
        parse_document_definition(value).map_err(|details| invalid_definition(details, route))?;
    level_one(definition, company_kind, route, fonts)
}

/// Leaves the images to the repository, which checks them in the transaction that stores them.
pub fn check_accepted_level_one(
    value: &Value,
    company_kind: CompanyKind,
    route: DefinitionRoute<'_>,
    fonts: &dyn FontCoverage,
    designed_format: bool,
) -> Result<DocumentDefinition, UseCaseError> {
    let definition = if designed_format {
        parse_any_definition(value)
    } else {
        parse_document_definition(value)
    }
    .map_err(|details| invalid_definition(details, route))?;
    level_one(definition, company_kind, route, fonts)
}

pub fn check_any_level_one(
    value: &Value,
    company_kind: CompanyKind,
    route: DefinitionRoute<'_>,
    fonts: &dyn FontCoverage,
    company_images: &HashMap<Uuid, ImagePurpose>,
) -> Result<DocumentDefinition, UseCaseError> {
    let definition =
        parse_any_definition(value).map_err(|details| invalid_definition(details, route))?;
    let definition = level_one(definition, company_kind, route, fonts)?;
    let missing = images_not_found(&definition, company_images);
    if missing.is_empty() {
        Ok(definition)
    } else {
        Err(invalid_definition(missing, route))
    }
}

pub fn convert_to_designed(
    value: &Value,
    company_kind: CompanyKind,
    fonts: &dyn FontCoverage,
    company_images: &HashMap<Uuid, ImagePurpose>,
) -> Result<Value, UseCaseError> {
    let check = |value: &Value| {
        check_any_level_one(
            value,
            company_kind,
            DefinitionRoute::BuilderPreview,
            fonts,
            company_images,
        )
    };
    let converted = document_definition_json(&check(value)?.into_designed());
    check(&converted)?;
    Ok(converted)
}

fn level_one(
    definition: DocumentDefinition,
    company_kind: CompanyKind,
    route: DefinitionRoute<'_>,
    fonts: &dyn FontCoverage,
) -> Result<DocumentDefinition, UseCaseError> {
    let stored = match route {
        DefinitionRoute::DraftSave { stored } => stored,
        DefinitionRoute::BuilderPreview | DefinitionRoute::Publish => None,
    };
    let covers = |text: &str| fonts.covers(text);
    match check_level_one(
        &definition,
        company_kind,
        stored,
        &TemplateLimits::CURRENT.document,
        &covers,
    ) {
        Ok(()) => Ok(definition),
        Err(LevelOneRefusal::NotFound) => Err(UseCaseError::NotFound("data_source")),
        Err(LevelOneRefusal::Invalid(details)) => Err(invalid_definition(details, route)),
    }
}

pub fn builder_preview_warnings(definition: &DocumentDefinition) -> Vec<PathMessage> {
    incomplete_items(definition)
}

pub fn publish_problems(
    definition: &DocumentDefinition,
    published: &[DocumentDefinition],
) -> Vec<PathMessage> {
    check_level_two(definition, published, &TemplateLimits::CURRENT.document)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::ports::fakes::font_coverage::FakeFontCoverage;
    use crate::enterprise::services::document_validation::{
        FREE_FIELD_IN_TEXT, FREE_FIELD_REMOVED, IMAGE_NOT_FOUND, TOO_MANY_PAGES_ON_PUBLISH,
        UNPRINTABLE_TEXT,
    };
    use crate::enterprise::services::fixtures::designed;

    fn definition(source: &str, role: Option<&str>, chip: Value) -> Value {
        json!({
            "format": 1, "kind": "document", "data_source": source, "partner_role": role,
            "free_fields": [],
            "body": [ { "type": "paragraph", "align": "justify", "content": [
                { "type": "text", "text": "Contrato " }, chip ] } ],
            "signatures": null
        })
    }

    fn with_field(id: &str) -> Value {
        let mut value = definition("none", None, json!({ "type": "free_field", "id": id }));
        value["free_fields"] = json!([
            { "id": id, "label": "Local", "type": "short_text", "max_chars": 60, "required": false }
        ]);
        value
    }

    fn detailed(error: UseCaseError) -> Detailed {
        match error {
            UseCaseError::Detailed(detailed) => *detailed,
            other => panic!("expected a detailed refusal, got {other:?}"),
        }
    }

    #[test]
    fn accepts_a_valid_definition() {
        let value = definition(
            "partner",
            Some("producer"),
            json!({ "type": "variable", "key": "partner.name" }),
        );
        let parsed = check_document_level_one(
            &value,
            CompanyKind::Farm,
            DefinitionRoute::BuilderPreview,
            &FakeFontCoverage::default(),
        )
        .unwrap();
        assert_eq!(document_definition_json(&parsed), value);
    }

    #[test]
    fn a_purchase_contract_on_a_farm_is_not_found() {
        let value = definition(
            "purchase_contract",
            Some("seller"),
            json!({ "type": "variable", "key": "contract.number" }),
        );
        for route in [
            DefinitionRoute::DraftSave { stored: None },
            DefinitionRoute::BuilderPreview,
            DefinitionRoute::Publish,
        ] {
            let error = check_document_level_one(
                &value,
                CompanyKind::Farm,
                route,
                &FakeFontCoverage::default(),
            )
            .unwrap_err();
            assert!(matches!(error, UseCaseError::NotFound(_)), "{error:?}");
        }
    }

    #[test]
    fn a_purchase_contract_on_a_grain_merchant_is_accepted() {
        let value = definition(
            "purchase_contract",
            Some("seller"),
            json!({ "type": "variable", "key": "contract.number" }),
        );
        assert!(
            check_document_level_one(
                &value,
                CompanyKind::GrainMerchant,
                DefinitionRoute::Publish,
                &FakeFontCoverage::default(),
            )
            .is_ok()
        );
    }

    #[test]
    fn a_draft_save_answers_the_first_detail_message_and_field() {
        let value = definition(
            "partner",
            Some("seller"),
            json!({ "type": "text", "text": "R$ 😀" }),
        );
        let refusal = detailed(
            check_document_level_one(
                &value,
                CompanyKind::Farm,
                DefinitionRoute::DraftSave { stored: None },
                &FakeFontCoverage::missing(&['😀']),
            )
            .unwrap_err(),
        );
        assert_eq!(refusal.code, "invalid");
        assert_eq!(refusal.status, DetailedStatus::UnprocessableEntity);
        assert_eq!(refusal.message, UNPRINTABLE_TEXT);
        assert_eq!(refusal.field.as_deref(), Some("body.0.content.1"));
        assert_eq!(
            refusal.details,
            [PathMessage::new("body.0.content.1", UNPRINTABLE_TEXT).at_offset(3)]
        );
    }

    #[test]
    fn publish_answers_the_incomplete_items_message_even_on_level_one() {
        let value = definition(
            "none",
            Some("seller"),
            json!({ "type": "variable", "key": "company.name" }),
        );
        let refusal = detailed(
            check_document_level_one(
                &value,
                CompanyKind::Farm,
                DefinitionRoute::Publish,
                &FakeFontCoverage::default(),
            )
            .unwrap_err(),
        );
        assert_eq!(refusal.message, PUBLISH_INCOMPLETE);
        assert_eq!(refusal.field.as_deref(), Some("partner_role"));
    }

    #[test]
    fn a_shape_error_is_a_detailed_invalid() {
        let mut value = with_field("f_localent");
        value["body"][0]["type"] = json!("table");
        let refusal = detailed(
            check_document_level_one(
                &value,
                CompanyKind::Farm,
                DefinitionRoute::BuilderPreview,
                &FakeFontCoverage::default(),
            )
            .unwrap_err(),
        );
        assert_eq!(refusal.field.as_deref(), Some("body.0"));
    }

    #[test]
    fn the_removal_guard_refuses_a_draft_save_that_drops_a_field_still_in_the_text() {
        let stored = parse_document_definition(&with_field("f_localent")).unwrap();
        let mut value = with_field("f_localent");
        value["free_fields"] = json!([]);
        let refusal = detailed(
            check_document_level_one(
                &value,
                CompanyKind::Farm,
                DefinitionRoute::DraftSave {
                    stored: Some(&stored),
                },
                &FakeFontCoverage::default(),
            )
            .unwrap_err(),
        );
        assert_eq!(
            refusal.details,
            [PathMessage::new(
                "free_fields.f_localent",
                FREE_FIELD_IN_TEXT
            )]
        );
    }

    #[test]
    fn the_removal_guard_runs_on_draft_save_only() {
        let mut value = with_field("f_localent");
        value["free_fields"] = json!([]);
        for route in [DefinitionRoute::BuilderPreview, DefinitionRoute::Publish] {
            let parsed = check_document_level_one(
                &value,
                CompanyKind::Farm,
                route,
                &FakeFontCoverage::default(),
            )
            .unwrap();
            assert_eq!(
                builder_preview_warnings(&parsed),
                [PathMessage::new("body.0.content.1", FREE_FIELD_REMOVED)]
            );
        }
    }

    #[test]
    fn a_chip_of_a_field_absent_from_the_stored_draft_is_only_incomplete() {
        let stored = parse_document_definition(&with_field("f_otherfld")).unwrap();
        let mut value = with_field("f_localent");
        value["free_fields"] = json!([]);
        assert!(
            check_document_level_one(
                &value,
                CompanyKind::Farm,
                DefinitionRoute::DraftSave {
                    stored: Some(&stored),
                },
                &FakeFontCoverage::default(),
            )
            .is_ok()
        );
    }

    #[test]
    fn publish_problems_add_the_page_breaks_over_ten_pages() {
        let mut value = with_field("f_localent");
        let breaks: Vec<Value> = (0..10).map(|_| json!({ "type": "page_break" })).collect();
        value["body"].as_array_mut().unwrap().extend(breaks);
        let parsed = parse_document_definition(&value).unwrap();
        assert_eq!(
            publish_problems(&parsed, &[]),
            [PathMessage::new("body", TOO_MANY_PAGES_ON_PUBLISH)]
        );
    }

    #[test]
    fn every_route_reports_the_offset_of_the_first_unprintable_scalar_of_each_node() {
        let value = json!({
            "format": 1, "kind": "document", "data_source": "none", "partner_role": null,
            "free_fields": [],
            "body": [
                { "type": "heading", "level": 1, "align": "center",
                  "content": [ { "type": "text", "text": "T\u{9}" } ] },
                { "type": "list", "style": "numbered", "align": "left", "items": [
                    { "content": [ { "type": "text", "text": "ok" } ] },
                    { "content": [ { "type": "text", "text": "😀e\u{301}\u{200B}" } ] } ] }
            ],
            "signatures": { "lines": [
                { "label": [ { "type": "text", "text": "A\u{2028}" } ], "caption": [] } ] }
        });
        let expected = vec![
            PathMessage::new("body.0.content.0", UNPRINTABLE_TEXT).at_offset(1),
            PathMessage::new("body.1.items.1.content.0", UNPRINTABLE_TEXT).at_offset(3),
            PathMessage::new("signatures.lines.0.label.0", UNPRINTABLE_TEXT).at_offset(1),
        ];
        for route in [
            DefinitionRoute::DraftSave { stored: None },
            DefinitionRoute::BuilderPreview,
            DefinitionRoute::Publish,
        ] {
            let refusal = detailed(
                check_document_level_one(
                    &value,
                    CompanyKind::GrainMerchant,
                    route,
                    &FakeFontCoverage::default(),
                )
                .unwrap_err(),
            );
            assert_eq!(refusal.code, "invalid");
            assert_eq!(refusal.status, DetailedStatus::UnprocessableEntity);
            assert_eq!(refusal.details, expected, "{route:?}");
            assert_eq!(refusal.field.as_deref(), Some("body.0.content.0"));
        }
    }

    #[test]
    fn a_form_definition_is_refused_on_kind_by_every_route_with_the_api_only_text() {
        let mut value = with_field("f_localent");
        value["kind"] = json!("form");
        for route in [
            DefinitionRoute::DraftSave { stored: None },
            DefinitionRoute::BuilderPreview,
        ] {
            let refusal = detailed(
                check_document_level_one(
                    &value,
                    CompanyKind::Farm,
                    route,
                    &FakeFontCoverage::default(),
                )
                .unwrap_err(),
            );
            assert_eq!(refusal.field.as_deref(), Some("kind"));
            assert_eq!(
                refusal.message,
                "Este tipo de modelo ainda não está disponível."
            );
        }
    }

    #[test]
    fn the_company_kind_is_the_only_input_to_the_purchase_contract_not_found() {
        let value = definition(
            "sale_contract",
            Some("buyer"),
            json!({ "type": "variable", "key": "contract.number" }),
        );
        for kind in [CompanyKind::Farm, CompanyKind::GrainMerchant] {
            assert!(
                check_document_level_one(
                    &value,
                    kind,
                    DefinitionRoute::Publish,
                    &FakeFontCoverage::default(),
                )
                .is_ok()
            );
        }
    }

    #[test]
    fn a_draft_with_every_kind_of_incompleteness_is_saved_and_warned_by_the_preview() {
        let value = json!({
            "format": 1, "kind": "document", "data_source": "none", "partner_role": null,
            "free_fields": [
                { "id": "f_aaaaaaaa", "label": "", "type": "money", "required": false }
            ],
            "body": [ { "type": "paragraph", "align": "left", "content": [
                { "type": "variable", "key": "partner.name" },
                { "type": "free_field", "id": "f_bbbbbbbb" } ] } ],
            "signatures": { "lines": [ { "label": [], "caption": [] } ] }
        });
        let parsed = check_document_level_one(
            &value,
            CompanyKind::Farm,
            DefinitionRoute::DraftSave { stored: None },
            &FakeFontCoverage::default(),
        )
        .unwrap();
        let warnings: Vec<String> = builder_preview_warnings(&parsed)
            .into_iter()
            .map(|detail| detail.path)
            .collect();
        assert_eq!(
            warnings,
            [
                "body.0.content.0",
                "body.0.content.1",
                "free_fields.f_aaaaaaaa.label",
                "signatures.lines.0.label"
            ]
        );
        assert_eq!(publish_problems(&parsed, &[]).len(), 4);
    }

    #[test]
    fn converts_to_the_designed_format_keeping_text_variables_and_free_fields() {
        let mut value = with_field("f_localent");
        value["signatures"] = json!({ "lines": [
            { "label": [ { "type": "text", "text": "PRODUTOR" } ], "caption": [] } ] });
        let converted = convert_to_designed(
            &value,
            CompanyKind::Farm,
            &FakeFontCoverage::default(),
            &HashMap::new(),
        )
        .unwrap();
        let mut expected = value.clone();
        expected["format"] = json!(2);
        expected["style"] = json!({ "preset": "classico", "accent": "#111111",
            "font": "dejavu_sans", "section": "plain", "spacing": "normal" });
        assert_eq!(converted, expected);
        assert_eq!(
            convert_to_designed(
                &converted,
                CompanyKind::Farm,
                &FakeFontCoverage::default(),
                &HashMap::new(),
            )
            .unwrap(),
            converted
        );
    }

    #[test]
    fn a_designed_definition_needs_the_images_of_the_company() {
        let value = document_definition_json(&designed());
        let check = |images: HashMap<Uuid, ImagePurpose>| {
            check_any_level_one(
                &value,
                CompanyKind::GrainMerchant,
                DefinitionRoute::BuilderPreview,
                &FakeFontCoverage::default(),
                &images,
            )
        };
        let images = HashMap::from([
            (Uuid::from_u128(11), ImagePurpose::Image),
            (Uuid::from_u128(12), ImagePurpose::Logo),
        ]);
        assert_eq!(check(images).unwrap(), designed());
        let refused = detailed(check(HashMap::new()).unwrap_err());
        assert_eq!(refused.message, IMAGE_NOT_FOUND);
    }

    #[test]
    fn the_document_check_reads_only_the_first_format() {
        let refused = detailed(
            check_document_level_one(
                &document_definition_json(&DocumentDefinition::empty().into_designed()),
                CompanyKind::Farm,
                DefinitionRoute::Publish,
                &FakeFontCoverage::default(),
            )
            .unwrap_err(),
        );
        assert!(refused.details.iter().any(|detail| detail.path == "format"));
    }
}

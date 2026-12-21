use serde_json::{Map, Value, json};
use shared_kernel::PathMessage;

use crate::enterprise::services::document_validation::{
    INVALID_VALUE, KIND_UNAVAILABLE, VARIABLE_NOT_OFFERED,
};
use crate::enterprise::value_objects::document_definition::{
    Align, BodyBlock, DOCUMENT_FORMAT, DataSource, DocumentDefinition, FreeField, FreeFieldId,
    FreeFieldType, FreeFieldTypeKey, HeadingLevel, Inline, ListStyle, Marks, PartnerRole,
    PlainInline, SignatureLine,
};
use crate::enterprise::value_objects::template_kind::TemplateKind;
use crate::enterprise::value_objects::variable_key::VariableKey;

const TOP_KEYS: &[&str] = &[
    "format",
    "kind",
    "data_source",
    "partner_role",
    "free_fields",
    "body",
    "signatures",
];

#[derive(Default)]
struct Parser {
    details: Vec<PathMessage>,
}

impl Parser {
    fn refuse(&mut self, path: impl Into<String>, message: &str) {
        let path = path.into();
        if self.details.iter().all(|detail| detail.path != path) {
            self.details.push(PathMessage::new(path, message));
        }
    }

    fn object<'v>(
        &mut self,
        value: &'v Value,
        path: &str,
        allowed: &[&str],
    ) -> Option<&'v Map<String, Value>> {
        let Some(object) = value.as_object() else {
            self.refuse(path, INVALID_VALUE);
            return None;
        };
        if object.keys().any(|key| !allowed.contains(&key.as_str())) {
            self.refuse(path, INVALID_VALUE);
            return None;
        }
        Some(object)
    }

    fn string<'v>(
        &mut self,
        object: &'v Map<String, Value>,
        key: &str,
        path: &str,
    ) -> Option<&'v str> {
        let value = object.get(key).and_then(Value::as_str);
        if value.is_none() {
            self.refuse(path, INVALID_VALUE);
        }
        value
    }

    fn enumerated<T>(
        &mut self,
        object: &Map<String, Value>,
        key: &str,
        path: &str,
        parse: impl Fn(&str) -> Option<T>,
    ) -> Option<T> {
        let parsed = object.get(key).and_then(Value::as_str).and_then(parse);
        if parsed.is_none() {
            self.refuse(path, INVALID_VALUE);
        }
        parsed
    }

    fn array<'v>(&mut self, value: Option<&'v Value>, path: &str) -> Option<&'v Vec<Value>> {
        let array = value.and_then(Value::as_array);
        if array.is_none() {
            self.refuse(path, INVALID_VALUE);
        }
        array
    }

    fn count(&mut self, object: &Map<String, Value>, key: &str, path: &str) -> Option<u32> {
        let count = object
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok());
        if count.is_none() {
            self.refuse(path, INVALID_VALUE);
        }
        count
    }

    fn marks(&mut self, value: Option<&Value>, path: &str) -> Option<Marks> {
        let Some(value) = value else {
            return Some(Marks::default());
        };
        let mut marks = Marks::default();
        let mut valid = true;
        match value.as_array() {
            Some(items) => {
                for item in items {
                    let slot = match item.as_str() {
                        Some("bold") => &mut marks.bold,
                        Some("italic") => &mut marks.italic,
                        Some("underline") => &mut marks.underline,
                        _ => {
                            valid = false;
                            continue;
                        }
                    };
                    if *slot {
                        valid = false;
                    }
                    *slot = true;
                }
            }
            None => valid = false,
        }
        if !valid {
            self.refuse(path, INVALID_VALUE);
            return None;
        }
        Some(marks)
    }

    fn text(&mut self, object: &Map<String, Value>, path: &str) -> Option<String> {
        let text = self.string(object, "text", path)?;
        if text.is_empty() {
            self.refuse(path, INVALID_VALUE);
            return None;
        }
        Some(text.to_string())
    }

    fn variable(&mut self, object: &Map<String, Value>, path: &str) -> Option<VariableKey> {
        let key = object
            .get("key")
            .and_then(Value::as_str)
            .and_then(VariableKey::parse);
        if key.is_none() {
            self.refuse(path, VARIABLE_NOT_OFFERED);
        }
        key
    }

    fn free_field_id(&mut self, object: &Map<String, Value>, path: &str) -> Option<FreeFieldId> {
        self.enumerated(object, "id", path, FreeFieldId::parse)
    }

    fn inline(&mut self, value: &Value, path: &str) -> Option<Inline> {
        let node_type = value.get("type").and_then(Value::as_str);
        let allowed: &[&str] = match node_type {
            Some("text") => &["type", "text", "marks"],
            Some("variable") => &["type", "key", "marks"],
            Some("free_field") => &["type", "id", "marks"],
            Some("line_break") => &["type"],
            _ => {
                self.refuse(path, INVALID_VALUE);
                return None;
            }
        };
        let object = self.object(value, path, allowed)?;
        if node_type == Some("line_break") {
            return Some(Inline::LineBreak);
        }
        let marks = self.marks(object.get("marks"), path);
        let node = match node_type {
            Some("text") => self.text(object, path).map(|text| Inline::Text {
                text,
                marks: Marks::default(),
            }),
            Some("variable") => self.variable(object, path).map(|key| Inline::Variable {
                key,
                marks: Marks::default(),
            }),
            _ => self
                .free_field_id(object, path)
                .map(|id| Inline::FreeField {
                    id,
                    marks: Marks::default(),
                }),
        };
        let (mut node, marks) = (node?, marks?);
        if let Inline::Text { marks: slot, .. }
        | Inline::Variable { marks: slot, .. }
        | Inline::FreeField { marks: slot, .. } = &mut node
        {
            *slot = marks;
        }
        Some(node)
    }

    fn plain_inline(&mut self, value: &Value, path: &str) -> Option<PlainInline> {
        let node_type = value.get("type").and_then(Value::as_str);
        let allowed: &[&str] = match node_type {
            Some("text") => &["type", "text"],
            Some("variable") => &["type", "key"],
            Some("free_field") => &["type", "id"],
            _ => {
                self.refuse(path, INVALID_VALUE);
                return None;
            }
        };
        let object = self.object(value, path, allowed)?;
        match node_type {
            Some("text") => self.text(object, path).map(PlainInline::Text),
            Some("variable") => self.variable(object, path).map(PlainInline::Variable),
            _ => self.free_field_id(object, path).map(PlainInline::FreeField),
        }
    }

    fn content(&mut self, value: Option<&Value>, path: &str) -> Option<Vec<Inline>> {
        let nodes = self.array(value, path)?;
        let parsed: Vec<Option<Inline>> = nodes
            .iter()
            .enumerate()
            .map(|(j, node)| self.inline(node, &format!("{path}.{j}")))
            .collect();
        parsed.into_iter().collect()
    }

    fn plain_content(&mut self, value: Option<&Value>, path: &str) -> Option<Vec<PlainInline>> {
        let nodes = self.array(value, path)?;
        let parsed: Vec<Option<PlainInline>> = nodes
            .iter()
            .enumerate()
            .map(|(j, node)| self.plain_inline(node, &format!("{path}.{j}")))
            .collect();
        parsed.into_iter().collect()
    }

    fn block(&mut self, value: &Value, path: &str) -> Option<BodyBlock> {
        let block_type = value.get("type").and_then(Value::as_str);
        let allowed: &[&str] = match block_type {
            Some("heading") => &["type", "level", "align", "content"],
            Some("paragraph") => &["type", "align", "content"],
            Some("list") => &["type", "style", "align", "items"],
            Some("page_break") => &["type"],
            _ => {
                self.refuse(path, INVALID_VALUE);
                return None;
            }
        };
        let object = self.object(value, path, allowed)?;
        if block_type == Some("page_break") {
            return Some(BodyBlock::PageBreak);
        }
        let align = self.enumerated(object, "align", path, Align::parse);
        match block_type {
            Some("heading") => {
                let level = object
                    .get("level")
                    .and_then(Value::as_u64)
                    .and_then(HeadingLevel::from_number);
                if level.is_none() {
                    self.refuse(path, INVALID_VALUE);
                }
                let content = self.content(object.get("content"), &format!("{path}.content"));
                Some(BodyBlock::Heading {
                    level: level?,
                    align: align?,
                    content: content?,
                })
            }
            Some("paragraph") => {
                let content = self.content(object.get("content"), &format!("{path}.content"));
                Some(BodyBlock::Paragraph {
                    align: align?,
                    content: content?,
                })
            }
            _ => {
                let style = self.enumerated(object, "style", path, ListStyle::parse);
                let items = self.array(object.get("items"), path)?;
                if items.is_empty() {
                    self.refuse(path, INVALID_VALUE);
                    return None;
                }
                let parsed: Vec<Option<Vec<Inline>>> = items
                    .iter()
                    .enumerate()
                    .map(|(k, item)| {
                        let item_path = format!("{path}.items.{k}");
                        let object = self.object(item, &item_path, &["content"])?;
                        self.content(object.get("content"), &format!("{item_path}.content"))
                    })
                    .collect();
                let items: Option<Vec<Vec<Inline>>> = parsed.into_iter().collect();
                Some(BodyBlock::List {
                    style: style?,
                    align: align?,
                    items: items?,
                })
            }
        }
    }

    fn free_field(&mut self, value: &Value) -> Option<FreeField> {
        let id = value
            .get("id")
            .and_then(Value::as_str)
            .and_then(FreeFieldId::parse);
        let Some(id) = id else {
            self.refuse("free_fields", INVALID_VALUE);
            return None;
        };
        let base = format!("free_fields.{}", id.as_str());
        let type_key = value
            .get("type")
            .and_then(Value::as_str)
            .and_then(FreeFieldTypeKey::parse);
        let Some(type_key) = type_key else {
            self.refuse(format!("{base}.type"), INVALID_VALUE);
            return None;
        };
        let allowed: &[&str] = match type_key {
            FreeFieldTypeKey::ShortText | FreeFieldTypeKey::LongText => {
                &["id", "label", "type", "max_chars", "required"]
            }
            FreeFieldTypeKey::Number => &["id", "label", "type", "decimals", "required"],
            FreeFieldTypeKey::Money | FreeFieldTypeKey::Date => {
                &["id", "label", "type", "required"]
            }
        };
        let object = self.object(value, &base, allowed)?;
        let label = self.string(object, "label", &format!("{base}.label"));
        let required = object.get("required").and_then(Value::as_bool);
        if required.is_none() {
            self.refuse(format!("{base}.required"), INVALID_VALUE);
        }
        let field_type = match type_key {
            FreeFieldTypeKey::ShortText => self
                .count(object, "max_chars", &format!("{base}.max_chars"))
                .map(|max_chars| FreeFieldType::ShortText { max_chars }),
            FreeFieldTypeKey::LongText => self
                .count(object, "max_chars", &format!("{base}.max_chars"))
                .map(|max_chars| FreeFieldType::LongText { max_chars }),
            FreeFieldTypeKey::Number => self
                .count(object, "decimals", &format!("{base}.decimals"))
                .map(|decimals| FreeFieldType::Number { decimals }),
            FreeFieldTypeKey::Money => Some(FreeFieldType::Money),
            FreeFieldTypeKey::Date => Some(FreeFieldType::Date),
        };
        Some(FreeField {
            id,
            label: label?.to_string(),
            field_type: field_type?,
            required: required?,
        })
    }

    fn signatures(&mut self, value: Option<&Value>) -> Option<Option<Vec<SignatureLine>>> {
        match value {
            Some(Value::Null) => return Some(None),
            None => {
                self.refuse("signatures", INVALID_VALUE);
                return None;
            }
            Some(_) => {}
        }
        let object = self.object(value?, "signatures", &["lines"])?;
        let lines = self.array(object.get("lines"), "signatures.lines")?;
        let parsed: Vec<Option<SignatureLine>> = lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let path = format!("signatures.lines.{i}");
                let object = self.object(line, &path, &["label", "caption"])?;
                let label = self.plain_content(object.get("label"), &format!("{path}.label"));
                let caption = self.plain_content(object.get("caption"), &format!("{path}.caption"));
                Some(SignatureLine {
                    label: label?,
                    caption: caption?,
                })
            })
            .collect();
        let lines: Option<Vec<SignatureLine>> = parsed.into_iter().collect();
        Some(Some(lines?))
    }
}

pub fn parse_document_definition(value: &Value) -> Result<DocumentDefinition, Vec<PathMessage>> {
    let mut parser = Parser::default();
    let Some(object) = value.as_object() else {
        return Err(vec![PathMessage::new("format", INVALID_VALUE)]);
    };
    for key in object
        .keys()
        .filter(|key| !TOP_KEYS.contains(&key.as_str()))
    {
        parser.refuse(key.as_str(), INVALID_VALUE);
    }
    if object.get("format").and_then(Value::as_u64) != Some(DOCUMENT_FORMAT) {
        parser.refuse("format", INVALID_VALUE);
    }
    match object
        .get("kind")
        .and_then(Value::as_str)
        .and_then(TemplateKind::parse)
    {
        Some(TemplateKind::Document) => {}
        Some(TemplateKind::Form) => parser.refuse("kind", KIND_UNAVAILABLE),
        None => parser.refuse("kind", INVALID_VALUE),
    }
    if !parser.details.is_empty() {
        return Err(parser.details);
    }

    let data_source = parser.enumerated(object, "data_source", "data_source", DataSource::parse);
    let partner_role = match object.get("partner_role") {
        Some(Value::Null) => Some(None),
        Some(Value::String(role)) => match PartnerRole::parse(role) {
            Some(role) => Some(Some(role)),
            None => {
                parser.refuse("partner_role", INVALID_VALUE);
                None
            }
        },
        _ => {
            parser.refuse("partner_role", INVALID_VALUE);
            None
        }
    };
    let free_fields = parser
        .array(object.get("free_fields"), "free_fields")
        .and_then(|fields| {
            let parsed: Vec<Option<FreeField>> = fields
                .iter()
                .map(|field| parser.free_field(field))
                .collect();
            parsed.into_iter().collect::<Option<Vec<FreeField>>>()
        });
    let body = parser.array(object.get("body"), "body").and_then(|blocks| {
        let parsed: Vec<Option<BodyBlock>> = blocks
            .iter()
            .enumerate()
            .map(|(i, block)| parser.block(block, &format!("body.{i}")))
            .collect();
        parsed.into_iter().collect::<Option<Vec<BodyBlock>>>()
    });
    let signatures = parser.signatures(object.get("signatures"));

    match (data_source, partner_role, free_fields, body, signatures) {
        (
            Some(data_source),
            Some(partner_role),
            Some(free_fields),
            Some(body),
            Some(signatures),
        ) if parser.details.is_empty() => Ok(DocumentDefinition {
            data_source,
            partner_role,
            free_fields,
            body,
            signatures,
        }),
        _ => Err(parser.details),
    }
}

fn marks_json(marks: Marks) -> Value {
    let names: Vec<&str> = [
        (marks.bold, "bold"),
        (marks.italic, "italic"),
        (marks.underline, "underline"),
    ]
    .into_iter()
    .filter_map(|(set, name)| set.then_some(name))
    .collect();
    json!(names)
}

fn with_marks(mut node: Value, marks: Marks) -> Value {
    if !marks.is_empty() {
        node["marks"] = marks_json(marks);
    }
    node
}

fn inline_json(node: &Inline) -> Value {
    match node {
        Inline::Text { text, marks } => with_marks(json!({ "type": "text", "text": text }), *marks),
        Inline::Variable { key, marks } => {
            with_marks(json!({ "type": "variable", "key": key.as_str() }), *marks)
        }
        Inline::FreeField { id, marks } => {
            with_marks(json!({ "type": "free_field", "id": id.as_str() }), *marks)
        }
        Inline::LineBreak => json!({ "type": "line_break" }),
    }
}

fn plain_inline_json(node: &PlainInline) -> Value {
    match node {
        PlainInline::Text(text) => json!({ "type": "text", "text": text }),
        PlainInline::Variable(key) => json!({ "type": "variable", "key": key.as_str() }),
        PlainInline::FreeField(id) => json!({ "type": "free_field", "id": id.as_str() }),
    }
}

fn block_json(block: &BodyBlock) -> Value {
    let content = |nodes: &[Inline]| Value::Array(nodes.iter().map(inline_json).collect());
    match block {
        BodyBlock::Heading {
            level,
            align,
            content: nodes,
        } => json!({
            "type": "heading",
            "level": level.number(),
            "align": align.as_str(),
            "content": content(nodes),
        }),
        BodyBlock::Paragraph {
            align,
            content: nodes,
        } => json!({ "type": "paragraph", "align": align.as_str(), "content": content(nodes) }),
        BodyBlock::List {
            style,
            align,
            items,
        } => json!({
            "type": "list",
            "style": style.as_str(),
            "align": align.as_str(),
            "items": items.iter().map(|item| json!({ "content": content(item) })).collect::<Vec<_>>(),
        }),
        BodyBlock::PageBreak => json!({ "type": "page_break" }),
    }
}

fn free_field_json(field: &FreeField) -> Value {
    let mut node = json!({
        "id": field.id.as_str(),
        "label": field.label,
        "type": field.field_type.key().as_str(),
        "required": field.required,
    });
    match field.field_type {
        FreeFieldType::ShortText { max_chars } | FreeFieldType::LongText { max_chars } => {
            node["max_chars"] = json!(max_chars);
        }
        FreeFieldType::Number { decimals } => node["decimals"] = json!(decimals),
        FreeFieldType::Money | FreeFieldType::Date => {}
    }
    node
}

pub fn document_definition_json(definition: &DocumentDefinition) -> Value {
    let plain = |nodes: &[PlainInline]| Value::Array(nodes.iter().map(plain_inline_json).collect());
    json!({
        "format": DOCUMENT_FORMAT,
        "kind": TemplateKind::Document.as_str(),
        "data_source": definition.data_source.as_str(),
        "partner_role": definition.partner_role.map(PartnerRole::as_str),
        "free_fields": definition.free_fields.iter().map(free_field_json).collect::<Vec<_>>(),
        "body": definition.body.iter().map(block_json).collect::<Vec<_>>(),
        "signatures": definition.signatures.as_ref().map(|lines| json!({
            "lines": lines
                .iter()
                .map(|line| json!({ "label": plain(&line.label), "caption": plain(&line.caption) }))
                .collect::<Vec<_>>(),
        })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ac_71_example() -> Value {
        json!({
            "format": 1,
            "kind": "document",
            "data_source": "purchase_contract",
            "partner_role": "seller",
            "free_fields": [
                { "id": "f_localent", "label": "Local de entrega", "type": "short_text", "max_chars": 60, "required": false }
            ],
            "body": [
                { "type": "heading", "level": 1, "align": "center", "content": [
                    { "type": "text", "text": "CONTRATO DE COMPRA E VENDA DE GRÃOS Nº " },
                    { "type": "variable", "key": "contract.number" } ] },
                { "type": "paragraph", "align": "justify", "content": [
                    { "type": "text", "text": "VENDEDOR: ", "marks": ["bold"] },
                    { "type": "variable", "key": "partner.name", "marks": ["bold"] },
                    { "type": "text", "text": ", CPF/CNPJ " },
                    { "type": "variable", "key": "partner.document" },
                    { "type": "line_break" },
                    { "type": "text", "text": "Entrega em " },
                    { "type": "free_field", "id": "f_localent" } ] },
                { "type": "list", "style": "numbered", "align": "justify", "items": [
                    { "content": [ { "type": "text", "text": "Primeira condição." } ] } ] },
                { "type": "page_break" }
            ],
            "signatures": { "lines": [
                { "label": [ { "type": "text", "text": "VENDEDOR" } ],
                  "caption": [ { "type": "variable", "key": "partner.name" } ] } ] }
        })
    }

    fn paths(value: &Value) -> Vec<(String, String)> {
        parse_document_definition(value)
            .unwrap_err()
            .into_iter()
            .map(|detail| (detail.path, detail.message))
            .collect()
    }

    fn refused(value: &Value, path: &str) {
        assert_eq!(
            paths(value),
            [(path.to_string(), INVALID_VALUE.to_string())]
        );
    }

    #[test]
    fn parses_the_adr_example() {
        let definition = parse_document_definition(&ac_71_example()).unwrap();
        assert_eq!(definition.data_source, DataSource::PurchaseContract);
        assert_eq!(definition.partner_role, Some(PartnerRole::Seller));
        assert_eq!(definition.body.len(), 4);
        assert_eq!(definition.chips().len(), 5);
    }

    #[test]
    fn writes_back_exactly_what_it_read() {
        let value = ac_71_example();
        let definition = parse_document_definition(&value).unwrap();
        assert_eq!(document_definition_json(&definition), value);
    }

    #[test]
    fn the_empty_document_round_trips() {
        let value = document_definition_json(&DocumentDefinition::empty());
        assert_eq!(
            value,
            json!({ "format": 1, "kind": "document", "data_source": "none", "partner_role": null,
                    "free_fields": [], "body": [], "signatures": null })
        );
        assert_eq!(
            parse_document_definition(&value).unwrap(),
            DocumentDefinition::empty()
        );
    }

    #[test]
    fn refuses_an_unknown_format() {
        let mut value = ac_71_example();
        value["format"] = json!(2);
        refused(&value, "format");
    }

    #[test]
    fn refuses_a_form_definition_until_slice_three() {
        let mut value = ac_71_example();
        value["kind"] = json!("form");
        assert_eq!(
            paths(&value),
            [("kind".to_string(), KIND_UNAVAILABLE.to_string())]
        );
    }

    #[test]
    fn refuses_an_unknown_kind() {
        let mut value = ac_71_example();
        value["kind"] = json!("ficha");
        refused(&value, "kind");
    }

    #[test]
    fn refuses_the_purchase_source_reserved_for_slice_two() {
        let mut value = ac_71_example();
        value["data_source"] = json!("purchase");
        refused(&value, "data_source");
    }

    #[test]
    fn refuses_an_unknown_partner_role() {
        let mut value = ac_71_example();
        value["partner_role"] = json!("owner");
        refused(&value, "partner_role");
    }

    #[test]
    fn refuses_an_unknown_property() {
        let mut value = ac_71_example();
        value["header"] = json!({});
        refused(&value, "header");
    }

    #[test]
    fn refuses_an_unknown_block_type_on_the_block() {
        let mut value = ac_71_example();
        value["body"][2] = json!({ "type": "table", "rows": [] });
        refused(&value, "body.2");
    }

    #[test]
    fn refuses_an_unknown_alignment_on_the_block() {
        let mut value = ac_71_example();
        value["body"][1]["align"] = json!("middle");
        refused(&value, "body.1");
    }

    #[test]
    fn refuses_a_third_heading_level() {
        let mut value = ac_71_example();
        value["body"][0]["level"] = json!(3);
        refused(&value, "body.0");
    }

    #[test]
    fn refuses_a_list_without_items() {
        let mut value = ac_71_example();
        value["body"][2]["items"] = json!([]);
        refused(&value, "body.2");
    }

    #[test]
    fn refuses_an_html_node_inside_a_list_item_by_position() {
        let mut value = ac_71_example();
        value["body"][2]["items"][0]["content"][0] = json!({ "type": "html", "html": "<b>x</b>" });
        refused(&value, "body.2.items.0.content.0");
    }

    #[test]
    fn refuses_an_empty_text_node() {
        let mut value = ac_71_example();
        value["body"][1]["content"][2]["text"] = json!("");
        refused(&value, "body.1.content.2");
    }

    #[test]
    fn refuses_an_unknown_or_repeated_mark() {
        let mut value = ac_71_example();
        value["body"][1]["content"][0]["marks"] = json!(["bold", "bold"]);
        refused(&value, "body.1.content.0");
        value["body"][1]["content"][0]["marks"] = json!(["strike"]);
        refused(&value, "body.1.content.0");
    }

    #[test]
    fn reports_a_path_once_when_a_node_has_several_problems() {
        let mut value = ac_71_example();
        value["body"][1]["content"][0] = json!({ "type": "text", "text": "", "marks": ["strike"] });
        refused(&value, "body.1.content.0");
    }

    #[test]
    fn refuses_a_key_the_catalog_does_not_know_on_its_chip() {
        let mut value = ac_71_example();
        value["body"][1]["content"][3]["key"] = json!("contract.margin");
        assert_eq!(
            paths(&value),
            [(
                "body.1.content.3".to_string(),
                VARIABLE_NOT_OFFERED.to_string()
            )]
        );
    }

    #[test]
    fn refuses_a_malformed_free_field_chip() {
        let mut value = ac_71_example();
        value["body"][1]["content"][6]["id"] = json!("f_LOCAL");
        refused(&value, "body.1.content.6");
    }

    #[test]
    fn refuses_marks_and_line_breaks_in_a_signature() {
        let mut value = ac_71_example();
        value["signatures"]["lines"][0]["label"][0]["marks"] = json!(["bold"]);
        refused(&value, "signatures.lines.0.label.0");
        let mut value = ac_71_example();
        value["signatures"]["lines"][0]["caption"][0] = json!({ "type": "line_break" });
        refused(&value, "signatures.lines.0.caption.0");
    }

    #[test]
    fn refuses_a_free_field_with_the_settings_of_another_type() {
        let mut value = ac_71_example();
        value["free_fields"][0]["decimals"] = json!(2);
        refused(&value, "free_fields.f_localent");
    }

    #[test]
    fn refuses_a_free_field_without_its_setting() {
        let mut value = ac_71_example();
        value["free_fields"][0]
            .as_object_mut()
            .unwrap()
            .remove("max_chars");
        refused(&value, "free_fields.f_localent.max_chars");
    }

    #[test]
    fn refuses_an_unknown_free_field_type() {
        let mut value = ac_71_example();
        value["free_fields"][0]["type"] = json!("choice");
        refused(&value, "free_fields.f_localent.type");
    }

    #[test]
    fn refuses_a_malformed_free_field_id() {
        let mut value = ac_71_example();
        value["free_fields"][0]["id"] = json!("local");
        refused(&value, "free_fields");
    }

    #[test]
    fn reads_each_free_field_shape() {
        let mut value = ac_71_example();
        value["free_fields"] = json!([
            { "id": "f_aaaaaaaa", "label": "Obs", "type": "long_text", "max_chars": 1000, "required": false },
            { "id": "f_bbbbbbbb", "label": "Qtd", "type": "number", "decimals": 2, "required": true },
            { "id": "f_cccccccc", "label": "Preço", "type": "money", "required": false },
            { "id": "f_dddddddd", "label": "Entrega", "type": "date", "required": false }
        ]);
        value["body"][1]["content"][6]["id"] = json!("f_aaaaaaaa");
        let definition = parse_document_definition(&value).unwrap();
        let types: Vec<FreeFieldType> = definition
            .free_fields
            .iter()
            .map(|field| field.field_type)
            .collect();
        assert_eq!(
            types,
            [
                FreeFieldType::LongText { max_chars: 1000 },
                FreeFieldType::Number { decimals: 2 },
                FreeFieldType::Money,
                FreeFieldType::Date
            ]
        );
        assert_eq!(document_definition_json(&definition), value);
    }

    #[test]
    fn reports_every_shape_problem_at_once() {
        let mut value = ac_71_example();
        value["data_source"] = json!("purchase");
        value["body"][0]["align"] = json!("middle");
        value["body"][3] = json!({ "type": "image" });
        assert_eq!(
            paths(&value)
                .into_iter()
                .map(|(path, _)| path)
                .collect::<Vec<_>>(),
            ["data_source", "body.0", "body.3"]
        );
    }
}

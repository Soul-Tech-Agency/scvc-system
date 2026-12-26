use std::collections::HashSet;

use serde::Deserialize;
use serde_json::{Value, json};
use shared_kernel::PathMessage;

use super::json::document_definition_json;
use crate::enterprise::value_objects::document_definition::DocumentDefinition;

pub const MAX_CHANGES: usize = 30;

pub const NO_CHANGES: &str = "Informe pelo menos uma mudança.";
pub const TOO_MANY_CHANGES: &str = "São mudanças demais para conferir de uma vez. Peça em partes.";
pub const NO_BLOCK: &str = "Este trecho não existe no rascunho. Leia o modelo de novo.";
pub const NO_FREE_FIELD: &str = "Este campo livre não existe no rascunho. Leia o modelo de novo.";
pub const CHANGED_TWICE: &str = "Cada item só pode mudar uma vez por pedido.";
pub const CONVERT_FIRST: &str = "A mudança para o novo visual precisa ser a primeira do pedido.";
pub const ALREADY_DESIGNED: &str = "Este modelo já usa o novo visual.";
pub const NEEDS_DESIGN: &str =
    "Este modelo ainda usa o visual antigo. Mude primeiro para o novo visual.";

/// A position is always the one of the draft as it was read, never of another change's result.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum DraftChange {
    InsertBlock {
        position: usize,
        block: Value,
    },
    ReplaceBlock {
        position: usize,
        block: Value,
    },
    RemoveBlock {
        position: usize,
    },
    SetDataSource {
        data_source: Value,
        partner_role: Value,
    },
    SetStyle {
        style: Value,
    },
    SetHeader {
        header: Value,
    },
    SetFooter {
        footer: Value,
    },
    SetSignatures {
        signatures: Value,
    },
    SetFreeField {
        field: Value,
    },
    RemoveFreeField {
        id: String,
    },
    ConvertToDesigned {},
}

impl DraftChange {
    fn needs_design(&self) -> bool {
        match self {
            Self::SetStyle { .. } | Self::SetHeader { .. } | Self::SetFooter { .. } => true,
            Self::InsertBlock { block, .. } | Self::ReplaceBlock { block, .. } => {
                matches!(block["type"].as_str(), Some("image" | "table"))
            }
            _ => false,
        }
    }
}

/// What a change took out of the draft and what it put in, whole.
#[derive(Debug, Clone, PartialEq)]
pub struct ShownChange {
    pub before: Option<Value>,
    pub after: Option<Value>,
}

enum Part {
    Nothing,
    Block(usize),
    FreeField(String),
    Source,
    Key(&'static str),
    Format,
}

impl Part {
    fn of(&self, definition: &Value) -> Option<Value> {
        match self {
            Self::Nothing => None,
            Self::Block(index) => definition["body"].get(index).cloned(),
            Self::FreeField(id) => free_field(definition, id).cloned(),
            Self::Source => Some(json!({
                "data_source": definition["data_source"],
                "partner_role": definition["partner_role"],
            })),
            Self::Key(key) => definition
                .get(key)
                .filter(|value| !value.is_null())
                .cloned(),
            Self::Format => Some(json!({ "format": definition["format"] })),
        }
    }
}

fn free_field<'a>(definition: &'a Value, id: &str) -> Option<&'a Value> {
    definition["free_fields"]
        .as_array()?
        .iter()
        .find(|field| field["id"] == id)
}

/// The definition after the changes, still to be validated as any draft that is saved.
pub struct ChangedDraft {
    pub definition: Value,
    parts: Vec<(Option<Value>, Part)>,
}

impl ChangedDraft {
    pub fn shown(self, validated: &DocumentDefinition) -> Vec<ShownChange> {
        let definition = document_definition_json(validated);
        self.parts
            .into_iter()
            .map(|(before, after)| ShownChange {
                before,
                after: after.of(&definition),
            })
            .collect()
    }
}

struct Editor {
    definition: Value,
    parts: Vec<(Option<Value>, Part)>,
    inserted: Vec<Vec<usize>>,
    fate: Vec<Option<usize>>,
    changed: HashSet<String>,
}

impl Editor {
    fn new(base: &DocumentDefinition, changes: usize) -> Self {
        let blocks = base.body.len();
        Self {
            definition: document_definition_json(base),
            parts: Vec::with_capacity(changes),
            inserted: vec![Vec::new(); blocks + 1],
            fate: vec![None; blocks],
            changed: HashSet::new(),
        }
    }

    fn once(&mut self, item: impl Into<String>) -> Result<(), &'static str> {
        if self.changed.insert(item.into()) {
            Ok(())
        } else {
            Err(CHANGED_TWICE)
        }
    }

    fn change(&mut self, before: Part, after: Part) {
        self.parts.push((before.of(&self.definition), after));
    }

    fn set(&mut self, key: &'static str, value: &Value) -> Result<(), &'static str> {
        self.once(key)?;
        self.change(Part::Key(key), Part::Key(key));
        self.definition[key] = value.clone();
        Ok(())
    }

    /// `null` takes the header or the footer out: the definition has no such key then.
    fn set_or_remove(&mut self, key: &'static str, value: &Value) -> Result<(), &'static str> {
        self.set(key, value)?;
        if value.is_null()
            && let Some(definition) = self.definition.as_object_mut()
        {
            definition.remove(key);
        }
        Ok(())
    }

    fn free_fields(&mut self) -> Result<&mut Vec<Value>, &'static str> {
        self.definition["free_fields"]
            .as_array_mut()
            .ok_or(NO_FREE_FIELD)
    }

    fn apply(&mut self, index: usize, change: &DraftChange) -> Result<(), &'static str> {
        match change {
            DraftChange::ConvertToDesigned {} => {
                self.parts
                    .push((Some(json!({ "format": 1 })), Part::Format));
            }
            DraftChange::InsertBlock { position, .. } => {
                self.inserted
                    .get_mut(*position)
                    .ok_or(NO_BLOCK)?
                    .push(index);
                self.change(Part::Nothing, Part::Nothing);
            }
            DraftChange::ReplaceBlock { position, .. } | DraftChange::RemoveBlock { position } => {
                let fate = self.fate.get_mut(*position).ok_or(NO_BLOCK)?;
                if fate.replace(index).is_some() {
                    return Err(CHANGED_TWICE);
                }
                self.change(Part::Block(*position), Part::Nothing);
            }
            DraftChange::SetDataSource {
                data_source,
                partner_role,
            } => {
                self.once("data_source")?;
                self.change(Part::Source, Part::Source);
                self.definition["data_source"] = data_source.clone();
                self.definition["partner_role"] = partner_role.clone();
            }
            DraftChange::SetStyle { style } => self.set("style", style)?,
            DraftChange::SetHeader { header } => self.set_or_remove("header", header)?,
            DraftChange::SetFooter { footer } => self.set_or_remove("footer", footer)?,
            DraftChange::SetSignatures { signatures } => self.set("signatures", signatures)?,
            DraftChange::SetFreeField { field } => {
                let id = field["id"].as_str().unwrap_or_default().to_string();
                self.once(format!("free_fields.{id}"))?;
                self.change(Part::FreeField(id.clone()), Part::FreeField(id.clone()));
                let fields = self.free_fields()?;
                match fields.iter_mut().find(|stored| stored["id"] == id) {
                    Some(stored) => *stored = field.clone(),
                    None => fields.push(field.clone()),
                }
            }
            DraftChange::RemoveFreeField { id } => {
                self.once(format!("free_fields.{id}"))?;
                if free_field(&self.definition, id).is_none() {
                    return Err(NO_FREE_FIELD);
                }
                self.change(Part::FreeField(id.clone()), Part::Nothing);
                self.free_fields()?.retain(|field| field["id"] != *id);
            }
        }
        Ok(())
    }

    fn place(&mut self, body: &mut Vec<Value>, index: usize, block: &Value) {
        self.parts[index].1 = Part::Block(body.len());
        body.push(block.clone());
    }

    fn finish(mut self, changes: &[DraftChange]) -> ChangedDraft {
        let stored = self.definition["body"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut body = Vec::with_capacity(stored.len() + changes.len());
        for position in 0..=stored.len() {
            for index in std::mem::take(&mut self.inserted[position]) {
                if let DraftChange::InsertBlock { block, .. } = &changes[index] {
                    self.place(&mut body, index, block);
                }
            }
            let Some(block) = stored.get(position) else {
                break;
            };
            match self.fate[position].map(|index| (index, &changes[index])) {
                None => body.push(block.clone()),
                Some((index, DraftChange::ReplaceBlock { block, .. })) => {
                    self.place(&mut body, index, block);
                }
                Some(_) => {}
            }
        }
        self.definition["body"] = Value::Array(body);
        ChangedDraft {
            definition: self.definition,
            parts: self.parts,
        }
    }
}

/// The one program that computes a change, for its preview and for its saving.
pub fn apply_changes(
    stored: &DocumentDefinition,
    changes: &[DraftChange],
) -> Result<ChangedDraft, Vec<PathMessage>> {
    if changes.is_empty() {
        return Err(vec![PathMessage::new("changes", NO_CHANGES)]);
    }
    if changes.len() > MAX_CHANGES {
        return Err(vec![PathMessage::new("changes", TOO_MANY_CHANGES)]);
    }
    let converts = matches!(changes.first(), Some(DraftChange::ConvertToDesigned {}));
    let already = stored.design.is_some();
    let mut editor = if converts {
        Editor::new(&stored.clone().into_designed(), changes.len())
    } else {
        Editor::new(stored, changes.len())
    };
    let mut refused = Vec::new();
    for (index, change) in changes.iter().enumerate() {
        let applied = if matches!(change, DraftChange::ConvertToDesigned {}) && index > 0 {
            Err(CONVERT_FIRST)
        } else if matches!(change, DraftChange::ConvertToDesigned {}) && already {
            Err(ALREADY_DESIGNED)
        } else if change.needs_design() && !already && !converts {
            Err(NEEDS_DESIGN)
        } else {
            editor.apply(index, change)
        };
        if let Err(message) = applied {
            refused.push(PathMessage::new(format!("changes.{index}"), message));
        }
    }
    if refused.is_empty() {
        Ok(editor.finish(changes))
    } else {
        Err(refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::definition::json::parse_any_definition;
    use crate::enterprise::services::fixtures::designed;

    fn text(text: &str) -> Value {
        json!({ "type": "paragraph", "align": "left",
                "content": [{ "type": "text", "text": text }] })
    }

    fn stored(texts: &[&str]) -> DocumentDefinition {
        let body: Vec<Value> = texts.iter().map(|value| text(value)).collect();
        parse_any_definition(&json!({
            "format": 1, "kind": "document", "data_source": "none", "partner_role": null,
            "free_fields": [{ "id": "f_localent", "label": "Local", "type": "short_text",
                              "max_chars": 60, "required": false }],
            "body": body, "signatures": null
        }))
        .unwrap()
    }

    fn changes(value: Value) -> Vec<DraftChange> {
        serde_json::from_value(value).unwrap()
    }

    fn applied(
        stored: &DocumentDefinition,
        value: Value,
    ) -> (DocumentDefinition, Vec<ShownChange>) {
        let changed =
            apply_changes(stored, &changes(value)).unwrap_or_else(|details| panic!("{details:?}"));
        let definition = parse_any_definition(&changed.definition).unwrap();
        let shown = changed.shown(&definition);
        (definition, shown)
    }

    fn refusal(stored: &DocumentDefinition, value: Value) -> (String, String) {
        let details = apply_changes(stored, &changes(value)).err().unwrap();
        (details[0].path.clone(), details[0].message.clone())
    }

    fn texts(definition: &DocumentDefinition) -> Vec<String> {
        document_definition_json(definition)["body"]
            .as_array()
            .unwrap()
            .iter()
            .map(|block| block["content"][0]["text"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn every_position_is_the_one_of_the_draft_that_was_read() {
        let (definition, shown) = applied(
            &stored(&["a", "b", "c"]),
            json!([
                { "op": "remove_block", "position": 0 },
                { "op": "insert_block", "position": 1, "block": text("x") },
                { "op": "insert_block", "position": 1, "block": text("y") },
                { "op": "replace_block", "position": 2, "block": text("z") },
                { "op": "insert_block", "position": 3, "block": text("fim") }
            ]),
        );
        assert_eq!(texts(&definition), ["x", "y", "b", "z", "fim"]);
        let change = |before: Option<&str>, after: Option<&str>| ShownChange {
            before: before.map(text),
            after: after.map(text),
        };
        assert_eq!(
            shown,
            [
                change(Some("a"), None),
                change(None, Some("x")),
                change(None, Some("y")),
                change(Some("c"), Some("z")),
                change(None, Some("fim")),
            ]
        );
    }

    #[test]
    fn refuses_a_position_out_of_the_draft_and_a_block_changed_twice() {
        let stored = stored(&["a"]);
        for (value, path, message) in [
            (
                json!([{ "op": "insert_block", "position": 2, "block": text("x") }]),
                "changes.0",
                NO_BLOCK,
            ),
            (
                json!([{ "op": "remove_block", "position": 1 }]),
                "changes.0",
                NO_BLOCK,
            ),
            (
                json!([{ "op": "insert_block", "position": 1, "block": text("x") },
                       { "op": "replace_block", "position": 1, "block": text("y") }]),
                "changes.1",
                NO_BLOCK,
            ),
            (
                json!([{ "op": "remove_block", "position": 0 },
                       { "op": "replace_block", "position": 0, "block": text("y") }]),
                "changes.1",
                CHANGED_TWICE,
            ),
            (
                json!([{ "op": "set_signatures", "signatures": null },
                       { "op": "set_signatures", "signatures": null }]),
                "changes.1",
                CHANGED_TWICE,
            ),
            (
                json!([{ "op": "remove_free_field", "id": "f_outroxxx" }]),
                "changes.0",
                NO_FREE_FIELD,
            ),
        ] {
            assert_eq!(
                refusal(&stored, value),
                (path.to_string(), message.to_string())
            );
        }
    }

    #[test]
    fn takes_from_one_to_thirty_changes() {
        let stored = stored(&["a"]);
        let insert = json!({ "op": "insert_block", "position": 0, "block": text("x") });
        assert_eq!(refusal(&stored, json!([])).1, NO_CHANGES);
        assert_eq!(
            refusal(&stored, json!(vec![insert.clone(); 31])).1,
            TOO_MANY_CHANGES
        );
        assert_eq!(
            texts(&applied(&stored, json!(vec![insert; 30])).0).len(),
            31
        );
    }

    #[test]
    fn the_source_the_signatures_and_the_free_fields_show_both_sides() {
        let label = json!([{ "type": "text", "text": "Vendedor" }]);
        let signatures = json!({ "lines": [{ "label": label, "caption": [] }] });
        let changed = json!({ "id": "f_localent", "label": "Entrega", "type": "date",
                              "required": true });
        let added = json!({ "id": "f_novocamp", "label": "Prazo", "type": "date",
                            "required": false });
        let (definition, shown) = applied(
            &stored(&["a"]),
            json!([
                { "op": "set_data_source", "data_source": "partner", "partner_role": "producer" },
                { "op": "set_signatures", "signatures": signatures },
                { "op": "set_free_field", "field": changed },
                { "op": "set_free_field", "field": added }
            ]),
        );
        assert_eq!(definition.free_fields.len(), 2);
        assert_eq!(
            shown[0],
            ShownChange {
                before: Some(json!({ "data_source": "none", "partner_role": null })),
                after: Some(json!({ "data_source": "partner", "partner_role": "producer" })),
            }
        );
        assert_eq!(
            (&shown[1].before, &shown[1].after),
            (&None, &Some(signatures))
        );
        assert_eq!(shown[2].before.as_ref().unwrap()["label"], "Local");
        assert_eq!(shown[2].after, Some(changed));
        assert_eq!((&shown[3].before, &shown[3].after), (&None, &Some(added)));

        let (definition, shown) = applied(
            &stored(&["a"]),
            json!([{ "op": "remove_free_field", "id": "f_localent" }]),
        );
        assert!(definition.free_fields.is_empty());
        assert_eq!(shown[0].before.as_ref().unwrap()["label"], "Local");
        assert_eq!(shown[0].after, None);
    }

    #[test]
    fn a_design_change_on_the_first_layout_asks_for_the_conversion_first() {
        let stored = stored(&["a"]);
        let style = json!({ "preset": "campo", "accent": "#1F6B3A", "font": "dejavu_sans",
                            "section": "boxed", "spacing": "normal" });
        let table = json!({ "type": "table", "look": "grid", "header_row": false,
                            "columns": [{ "width": 1, "align": "left" }],
                            "rows": [[{ "content": [] }]] });
        for change in [
            json!({ "op": "set_style", "style": style }),
            json!({ "op": "set_header", "header": null }),
            json!({ "op": "set_footer", "footer": null }),
            json!({ "op": "insert_block", "position": 0, "block": table }),
        ] {
            assert_eq!(refusal(&stored, json!([change])).1, NEEDS_DESIGN);
        }
        let convert = json!({ "op": "convert_to_designed" });
        let set = json!({ "op": "set_style", "style": style });
        assert_eq!(
            refusal(
                &stored,
                json!([{ "op": "remove_block", "position": 0 }, convert])
            ),
            ("changes.1".to_string(), CONVERT_FIRST.to_string())
        );
        let (definition, shown) = applied(&stored, json!([convert, set]));
        assert_eq!(definition.format(), 2);
        assert_eq!(shown[0].before, Some(json!({ "format": 1 })));
        assert_eq!(shown[0].after, Some(json!({ "format": 2 })));
        assert_eq!(shown[1].before.as_ref().unwrap()["preset"], "classico");
        assert_eq!(shown[1].after, Some(style));
        assert_eq!(refusal(&definition, json!([convert])).1, ALREADY_DESIGNED);
    }

    #[test]
    fn null_takes_the_header_and_the_footer_out() {
        let (definition, shown) = applied(
            &designed(),
            json!([{ "op": "set_header", "header": null }, { "op": "set_footer", "footer": null }]),
        );
        let design = definition.design.unwrap();
        assert!(design.header.is_none() && design.footer.is_none());
        assert!(
            shown
                .iter()
                .all(|change| change.before.is_some() && change.after.is_none())
        );
    }

    #[test]
    fn an_unknown_change_or_a_missing_part_is_not_read() {
        for value in [
            json!([{ "op": "publish" }]),
            json!([{ "op": "set_header" }]),
            json!([{ "op": "set_data_source", "data_source": "none" }]),
            json!([{ "op": "convert_to_designed", "extra": 1 }]),
            json!([{ "op": "remove_block", "position": -1 }]),
        ] {
            assert!(serde_json::from_value::<Vec<DraftChange>>(value).is_err());
        }
    }
}

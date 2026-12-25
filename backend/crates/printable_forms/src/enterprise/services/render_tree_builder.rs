use super::widest_value::{
    WIDEST_DOCUMENT_WITH_LETTERS, is_document, widest_of_free_field, widest_of_variable,
};
use crate::enterprise::value_objects::designed_tree::{
    DesignedBlock, DesignedTable, DesignedTree, DocumentTree, WidestValue,
};
use crate::enterprise::value_objects::document_catalog::DocumentCatalog;
use crate::enterprise::value_objects::document_definition::{
    BodyBlock, DOCUMENT_FORMAT, DocumentDefinition, FreeFieldId, Inline, Marks, PlainInline,
};
use crate::enterprise::value_objects::document_design::{
    DocumentDesign, DocumentFooter, FooterCompanyItem, TableBlock,
};
use crate::enterprise::value_objects::document_values::DocumentValues;
use crate::enterprise::value_objects::layout_revision::LayoutRevision;
use crate::enterprise::value_objects::render_tree::{
    Bounded, CutReason, RenderBlock, RenderSignature, RenderTree, Run,
};
use crate::enterprise::value_objects::template_limits::DocumentLimits;
use crate::enterprise::value_objects::variable_key::VariableKey;

pub const FREE_FIELDS_GROUP_LABEL: &str = "Campos livres";
const REMOVED_FREE_FIELD_LABEL: &str = "?";
const FOOTER_LINES: [&[(FooterCompanyItem, &str)]; 3] = [
    &[(FooterCompanyItem::Name, "")],
    &[
        (FooterCompanyItem::Document, "CPF/CNPJ: "),
        (FooterCompanyItem::StateRegistration, "Inscrição estadual: "),
    ],
    &[(FooterCompanyItem::Address, "")],
];
const FOOTER_SEPARATOR: &str = " · ";

#[derive(Debug, Clone, Copy)]
pub enum RenderValues<'a> {
    Bracketed,
    Resolved(&'a DocumentValues),
}

fn text_run(text: String, marks: Marks, highlight: bool) -> Run {
    Run::Text {
        text,
        bold: marks.bold,
        italic: marks.italic,
        underline: marks.underline,
        highlight,
    }
}

fn value_runs(text: Option<&str>, marks: Marks) -> Vec<Run> {
    let Some(text) = text else {
        return vec![Run::Blank {
            bold: marks.bold,
            italic: marks.italic,
            underline: marks.underline,
        }];
    };
    let mut runs = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            runs.push(Run::Break);
        }
        if !line.is_empty() {
            runs.push(text_run(line.to_string(), marks, false));
        }
    }
    runs
}

struct Builder<'a> {
    definition: &'a DocumentDefinition,
    values: RenderValues<'a>,
}

impl Builder<'_> {
    fn variable(&self, key: VariableKey, marks: Marks) -> Vec<Run> {
        let catalog = DocumentCatalog::CURRENT;
        match self.values {
            RenderValues::Bracketed => {
                let group = catalog.group_label(key, self.definition.partner_role);
                let label = catalog
                    .variable(key)
                    .map(|variable| variable.label)
                    .unwrap_or_default();
                vec![text_run(format!("[{group} › {label}]"), marks, true)]
            }
            RenderValues::Resolved(values) => value_runs(
                values
                    .variables
                    .get(&key)
                    .and_then(|variable| variable.text.as_deref()),
                marks,
            ),
        }
    }

    fn free_field(&self, id: &FreeFieldId, marks: Marks) -> Vec<Run> {
        match self.values {
            RenderValues::Bracketed => {
                let label = self
                    .definition
                    .free_field(id)
                    .map_or(REMOVED_FREE_FIELD_LABEL, |field| field.label.as_str());
                vec![text_run(
                    format!("[{FREE_FIELDS_GROUP_LABEL} › {label}]"),
                    marks,
                    true,
                )]
            }
            RenderValues::Resolved(values) => value_runs(
                values
                    .free_fields
                    .get(id)
                    .and_then(|field| field.text.as_deref()),
                marks,
            ),
        }
    }

    fn inline(&self, nodes: &[Inline]) -> Vec<Run> {
        nodes
            .iter()
            .flat_map(|node| match node {
                Inline::Text { text, marks } => vec![text_run(text.clone(), *marks, false)],
                Inline::Variable { key, marks } => self.variable(*key, *marks),
                Inline::FreeField { id, marks } => self.free_field(id, *marks),
                Inline::LineBreak => vec![Run::Break],
            })
            .collect()
    }

    fn plain(&self, nodes: &[PlainInline]) -> Vec<Run> {
        let plain = Marks::default();
        nodes
            .iter()
            .flat_map(|node| match node {
                PlainInline::Text(text) => vec![text_run(text.clone(), plain, false)],
                PlainInline::Variable(key) => self.variable(*key, plain),
                PlainInline::FreeField(id) => self.free_field(id, plain),
            })
            .collect()
    }

    fn block(&self, block: &BodyBlock) -> Option<RenderBlock> {
        Some(match block {
            BodyBlock::Heading {
                level,
                align,
                content,
            } => RenderBlock::Heading {
                level: *level,
                align: *align,
                runs: self.inline(content),
            },
            BodyBlock::Paragraph { align, content } => RenderBlock::Paragraph {
                align: *align,
                runs: self.inline(content),
            },
            BodyBlock::List {
                style,
                align,
                items,
            } => RenderBlock::List {
                style: *style,
                align: *align,
                items: items.iter().map(|item| self.inline(item)).collect(),
            },
            BodyBlock::PageBreak => RenderBlock::PageBreak,
            BodyBlock::Image(_) | BodyBlock::Table(_) => return None,
        })
    }

    fn widest_values(&self, index: usize, table: &TableBlock) -> Vec<WidestValue> {
        let mut widest = Vec::new();
        for (r, row) in table.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                for (j, node) in cell.iter().enumerate() {
                    let (text, marks) = match node {
                        Inline::Variable { key, marks } => (widest_of_variable(*key), marks),
                        Inline::FreeField { id, marks } => {
                            let field = self.definition.free_field(id);
                            let text =
                                field.and_then(|field| widest_of_free_field(field.field_type));
                            (text, marks)
                        }
                        Inline::Text { .. } | Inline::LineBreak => continue,
                    };
                    let value = |text: String, refused: bool| WidestValue {
                        path: format!("body.{index}.rows.{r}.{c}.content.{j}"),
                        column: c,
                        text,
                        bold: marks.bold || (table.header_row && r == 0),
                        italic: marks.italic,
                        refused,
                    };
                    widest.extend(text.map(|text| value(text, true)));
                    if matches!(node, Inline::Variable { key, .. } if is_document(*key)) {
                        widest.push(value(WIDEST_DOCUMENT_WITH_LETTERS.to_string(), false));
                    }
                }
            }
        }
        widest
    }

    fn designed_block(&self, index: usize, block: &BodyBlock) -> DesignedBlock {
        match (self.block(block), block) {
            (Some(text), _) => DesignedBlock::Text(text),
            (None, BodyBlock::Table(table)) => DesignedBlock::Table(DesignedTable {
                look: table.look,
                header_row: table.header_row,
                columns: table.columns.clone(),
                widest: match self.values {
                    RenderValues::Bracketed => self.widest_values(index, table),
                    RenderValues::Resolved(_) => Vec::new(),
                },
                rows: table
                    .rows
                    .iter()
                    .map(|row| row.iter().map(|cell| self.inline(cell)).collect())
                    .collect(),
            }),
            (None, _) => DesignedBlock::Image,
        }
    }

    fn footer_line(
        &self,
        footer: &DocumentFooter,
        items: &[(FooterCompanyItem, &str)],
    ) -> Vec<Run> {
        let plain = Marks::default();
        let mut line = Vec::new();
        for (item, label) in items {
            if !footer.company.contains(item) {
                continue;
            }
            let value = self.variable(item.variable(), plain);
            if !value.iter().any(|run| matches!(run, Run::Text { .. })) {
                continue;
            }
            let separator = if line.is_empty() {
                ""
            } else {
                FOOTER_SEPARATOR
            };
            let label = format!("{separator}{label}");
            if !label.is_empty() {
                line.push(text_run(label, plain, false));
            }
            line.extend(value);
        }
        line
    }

    fn footer(&self, footer: &DocumentFooter) -> Vec<Vec<Run>> {
        let typed = footer
            .text
            .iter()
            .filter(|text| !text.trim().is_empty())
            .map(|text| vec![text_run(text.clone(), Marks::default(), false)]);
        FOOTER_LINES
            .iter()
            .map(|items| self.footer_line(footer, items))
            .filter(|line| !line.is_empty())
            .chain(typed)
            .collect()
    }

    fn signatures(&self) -> Option<Vec<RenderSignature>> {
        self.definition.signatures.as_ref().map(|lines| {
            lines
                .iter()
                .map(|line| RenderSignature {
                    label: self.plain(&line.label),
                    caption: self.plain(&line.caption),
                })
                .collect()
        })
    }
}

pub fn build_document_tree(
    definition: &DocumentDefinition,
    values: RenderValues<'_>,
) -> Bounded<DocumentTree> {
    match &definition.design {
        None => build_render_tree(definition, values, &LayoutRevision::First.limits())
            .map(DocumentTree::First),
        Some(design) => build_designed_tree(definition, design, values).map(DocumentTree::Designed),
    }
}

fn build_designed_tree(
    definition: &DocumentDefinition,
    design: &DocumentDesign,
    values: RenderValues<'_>,
) -> Bounded<DesignedTree> {
    let builder = Builder { definition, values };
    let blocks = definition
        .body
        .iter()
        .enumerate()
        .map(|(index, block)| builder.designed_block(index, block))
        .collect();
    let footer = design
        .footer
        .as_ref()
        .map(|footer| builder.footer(footer))
        .unwrap_or_default();
    DesignedTree::bound(design, blocks, builder.signatures()).map(|tree| tree.with_footer(footer))
}

pub fn build_render_tree(
    definition: &DocumentDefinition,
    values: RenderValues<'_>,
    limits: &DocumentLimits,
) -> Bounded {
    let builder = Builder { definition, values };
    let blocks = definition
        .body
        .iter()
        .filter_map(|block| builder.block(block))
        .collect();
    let bounded = RenderTree::bound(blocks, builder.signatures(), limits);
    if definition.format() == DOCUMENT_FORMAT {
        bounded
    } else {
        bounded.cut_for(CutReason::OtherFormat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::services::document_snapshot::{PrintContext, freeze, resolve_variables};
    use crate::enterprise::services::fixtures::*;
    use crate::enterprise::services::free_values::CheckedFreeValues;
    use crate::enterprise::value_objects::document_definition::{Align, DataSource, FreeFieldType};
    use crate::enterprise::value_objects::document_design::{TableColumn, TableLook};
    use crate::enterprise::value_objects::document_values::FreeValue;
    use crate::enterprise::value_objects::print_sources::{ContractPrint, RecordPrint};
    use crate::enterprise::value_objects::template_limits::TemplateLimits;

    const LIMITS: DocumentLimits = TemplateLimits::CURRENT.document;

    fn plain(text: &str, highlight: bool) -> Run {
        Run::Text {
            text: text.to_string(),
            bold: false,
            italic: false,
            underline: false,
            highlight,
        }
    }

    fn runs(tree: &Bounded, block: usize) -> Vec<Run> {
        match &tree.tree().blocks()[block] {
            RenderBlock::Heading { runs, .. } | RenderBlock::Paragraph { runs, .. } => runs.clone(),
            other => panic!("not a text block: {other:?}"),
        }
    }

    #[test]
    fn the_builder_preview_prints_each_chip_as_its_bracketed_name_highlighted() {
        let mut definition = ac_72();
        definition.body.push(paragraph(vec![f("f_removido")]));
        let tree = build_render_tree(&definition, RenderValues::Bracketed, &LIMITS);
        assert_eq!(
            runs(&tree, 1)[..2],
            [plain("Produtor: ", false), plain("[Produtor › Nome]", true)]
        );
        assert_eq!(runs(&tree, 3)[1], plain("[Campos livres › Produto]", true));
        assert_eq!(
            runs(&tree, 0)[1],
            plain("[Documento › Número do documento]", true)
        );
        assert_eq!(runs(&tree, 7), [plain("[Campos livres › ?]", true)]);
        let signatures = tree.tree().signatures().unwrap();
        assert_eq!(signatures[0].caption, [plain("[Produtor › Nome]", true)]);
        assert_eq!(signatures[1].caption, [plain("[Empresa › Nome]", true)]);
    }

    #[test]
    fn a_chip_keeps_the_marks_around_it() {
        let definition = DocumentDefinition {
            body: vec![paragraph(vec![Inline::Variable {
                key: VariableKey::CompanyName,
                marks: Marks {
                    bold: true,
                    italic: true,
                    underline: false,
                },
            }])],
            ..DocumentDefinition::empty()
        };
        let tree = build_render_tree(&definition, RenderValues::Bracketed, &LIMITS);
        assert_eq!(
            runs(&tree, 0),
            [Run::Text {
                text: "[Empresa › Nome]".to_string(),
                bold: true,
                italic: true,
                underline: false,
                highlight: true,
            }]
        );
    }

    fn issued(
        definition: &DocumentDefinition,
        record: &RecordPrint,
        free: CheckedFreeValues,
    ) -> DocumentValues {
        let context = PrintContext {
            company: &company(true),
            record,
            today: day(2026, 12, 21),
            number: Some(1),
        };
        let variables = resolve_variables(definition, &context, &|_: &str| None).unwrap();
        freeze(definition, &context, variables, &free)
    }

    #[test]
    fn real_values_print_as_text_null_as_a_blank_and_not_applicable_as_nothing() {
        let definition = DocumentDefinition {
            data_source: DataSource::PurchaseContract,
            partner_role: Some(
                crate::enterprise::value_objects::document_definition::PartnerRole::Seller,
            ),
            body: vec![paragraph(vec![
                v(VariableKey::PartnerName),
                v(VariableKey::PartnerStateRegistration),
                v(VariableKey::ContractPremiumPerSack),
                Inline::LineBreak,
                v(VariableKey::ContractNotes),
            ])],
            ..DocumentDefinition::empty()
        };
        let record = RecordPrint::Contract {
            contract: Box::new(ContractPrint {
                notes: Some("um\ndois".to_string()),
                ..contract_005()
            }),
            partner: Some(agro_boa_safra()),
        };
        let values = issued(&definition, &record, CheckedFreeValues::default());
        let tree = build_render_tree(&definition, RenderValues::Resolved(&values), &LIMITS);
        assert_eq!(
            runs(&tree, 0),
            [
                plain("Agro Boa Safra Ltda.", false),
                Run::Blank {
                    bold: false,
                    italic: false,
                    underline: false
                },
                Run::Break,
                plain("um", false),
                Run::Break,
                plain("dois", false),
            ]
        );
    }

    #[test]
    fn free_fields_print_their_text_or_a_blank_and_long_text_lines_as_breaks() {
        let definition = DocumentDefinition {
            free_fields: vec![
                free_field(
                    "f_observac",
                    "Obs",
                    FreeFieldType::LongText { max_chars: 1_000 },
                    false,
                ),
                free_field(
                    "f_produtox",
                    "Produto",
                    FreeFieldType::ShortText { max_chars: 60 },
                    false,
                ),
            ],
            body: vec![paragraph(vec![f("f_observac"), f("f_produtox")])],
            ..DocumentDefinition::empty()
        };
        let mut free = CheckedFreeValues::default();
        free.values.insert(
            crate::enterprise::value_objects::document_definition::FreeFieldId::parse("f_observac")
                .unwrap(),
            FreeValue::Text("a\n\nb".to_string()),
        );
        let values = issued(&definition, &RecordPrint::None, free);
        let tree = build_render_tree(&definition, RenderValues::Resolved(&values), &LIMITS);
        assert_eq!(
            runs(&tree, 0),
            [
                plain("a", false),
                Run::Break,
                Run::Break,
                plain("b", false),
                Run::Blank {
                    bold: false,
                    italic: false,
                    underline: false
                },
            ]
        );
    }

    #[test]
    fn the_ac_71_tree_is_whole_and_keeps_its_signatures() {
        let definition = ac_71(DataSource::PurchaseContract);
        let record = RecordPrint::Contract {
            contract: Box::new(contract_004()),
            partner: Some(joao()),
        };
        let values = issued(&definition, &record, CheckedFreeValues::default());
        let tree = build_render_tree(&definition, RenderValues::Resolved(&values), &LIMITS);
        assert_eq!(tree.cut_reason(), None);
        assert_eq!(
            runs(&tree, 0),
            [
                plain("CONTRATO DE COMPRA E VENDA DE GRÃOS Nº ", false),
                plain("004/2026", false)
            ]
        );
        assert_eq!(tree.tree().signatures().map(<[_]>::len), Some(2));
    }

    #[test]
    fn values_that_push_the_tree_over_the_budget_cut_it() {
        let ids: Vec<String> = ('a'..='z')
            .map(|letter| format!("f_{}", letter.to_string().repeat(8)))
            .collect();
        let mut definition = DocumentDefinition::empty();
        let mut free = CheckedFreeValues::default();
        for id in &ids {
            definition.free_fields.push(free_field(
                id,
                id,
                FreeFieldType::LongText { max_chars: 1_000 },
                false,
            ));
            definition.body.push(paragraph(vec![f(id)]));
            free.values.insert(
                crate::enterprise::value_objects::document_definition::FreeFieldId::parse(id)
                    .unwrap(),
                FreeValue::Text(vec!["x".repeat(18); 51].join("\n")),
            );
        }
        let bracketed = build_render_tree(&definition, RenderValues::Bracketed, &LIMITS);
        assert_eq!(bracketed.cut_reason(), None);
        let values = issued(&definition, &RecordPrint::None, free);
        let tree = build_render_tree(&definition, RenderValues::Resolved(&values), &LIMITS);
        assert_eq!(tree.cut_reason(), Some(CutReason::RenderBudget));
        assert!(
            tree.tree().weight(&LIMITS.render_budget.weights)
                <= LIMITS.render_budget.weighted_chars
        );
    }

    #[test]
    fn page_breaks_and_alignment_reach_the_tree() {
        let definition = DocumentDefinition {
            body: vec![paragraph(vec![t("a")]), BodyBlock::PageBreak],
            ..DocumentDefinition::empty()
        };
        let tree = build_render_tree(&definition, RenderValues::Bracketed, &LIMITS);
        assert_eq!(
            tree.tree().blocks(),
            [
                RenderBlock::Paragraph {
                    align: Align::Justify,
                    runs: vec![plain("a", false)]
                },
                RenderBlock::PageBreak
            ]
        );
    }

    #[test]
    fn a_designed_definition_is_never_whole_in_the_first_layout() {
        let old = ac_72();
        assert!(
            build_render_tree(&old, RenderValues::Bracketed, &LIMITS)
                .into_whole()
                .is_ok()
        );
        for definition in [old.into_designed(), designed()] {
            assert_eq!(
                build_render_tree(&definition, RenderValues::Bracketed, &LIMITS).into_whole(),
                Err(CutReason::OtherFormat)
            );
        }
    }

    #[test]
    fn the_format_chooses_the_tree_and_what_is_not_drawn_is_not_whole() {
        let old = build_document_tree(&ac_72(), RenderValues::Bracketed);
        let expected = build_render_tree(&ac_72(), RenderValues::Bracketed, &LIMITS);
        assert_eq!(
            old.into_whole(),
            expected.into_whole().map(DocumentTree::First)
        );

        let converted = build_document_tree(&ac_72().into_designed(), RenderValues::Bracketed);
        let tree = converted.into_whole().unwrap();
        assert_eq!(tree.revision(), LayoutRevision::Designed);
        let DocumentTree::Designed(tree) = tree else {
            panic!("the first layout");
        };
        assert_eq!(tree.blocks().len(), ac_72().body.len());

        let image_and_header = build_document_tree(&designed(), RenderValues::Bracketed);
        assert_eq!(image_and_header.cut_reason(), Some(CutReason::NotDrawnYet));
        let DocumentTree::Designed(tree) = image_and_header.tree() else {
            panic!("the first layout");
        };
        assert_eq!(
            tree.blocks()[1],
            DesignedBlock::Table(DesignedTable {
                look: TableLook::Bands,
                header_row: true,
                columns: vec![
                    TableColumn {
                        width: 1,
                        align: Align::Left
                    };
                    2
                ],
                widest: [("00.000.000/0000-00", true), ("WW.WWW.WWW/WWWW-00", false)]
                    .map(|(text, refused)| WidestValue {
                        path: "body.1.rows.1.1.content.0".to_string(),
                        column: 1,
                        text: text.to_string(),
                        bold: false,
                        italic: false,
                        refused,
                    })
                    .to_vec(),
                rows: vec![
                    vec![
                        vec![plain("Vendedor", false)],
                        vec![plain("Documento", false)]
                    ],
                    vec![
                        vec![plain("[Vendedor › Nome]", true)],
                        vec![plain("[Vendedor › CPF/CNPJ]", true)],
                    ],
                ]
            })
        );
    }

    #[test]
    fn the_footer_prints_the_registered_items_in_order_and_leaves_out_the_missing_ones() {
        let definition = DocumentDefinition {
            body: vec![paragraph(vec![t("a")])],
            design: Some(DocumentDesign {
                footer: Some(DocumentFooter {
                    company: FooterCompanyItem::ALL.to_vec(),
                    text: Some("Telefone (64) 3000-0000".to_string()),
                }),
                ..DocumentDesign::CLASSICO
            }),
            ..DocumentDefinition::empty()
        };
        let lines = |values: RenderValues<'_>| -> Vec<String> {
            let tree = build_document_tree(&definition, values)
                .into_whole()
                .unwrap();
            let DocumentTree::Designed(tree) = tree else {
                panic!("the first layout");
            };
            tree.footer()
                .iter()
                .map(|line| {
                    line.iter()
                        .map(|run| match run {
                            Run::Text { text, .. } => text.as_str(),
                            other => panic!("not a text: {other:?}"),
                        })
                        .collect()
                })
                .collect()
        };
        assert_eq!(
            lines(RenderValues::Bracketed),
            [
                "[Empresa › Nome]",
                "CPF/CNPJ: [Empresa › CPF/CNPJ] · Inscrição estadual: [Empresa › Inscrição estadual]",
                "[Empresa › Endereço completo]",
                "Telefone (64) 3000-0000",
            ]
        );

        let mut values = issued(
            &definition,
            &RecordPrint::None,
            CheckedFreeValues::default(),
        );
        assert_eq!(values.variables.len(), 4);
        for key in [
            VariableKey::CompanyStateRegistration,
            VariableKey::CompanyAddress,
        ] {
            values.variables.get_mut(&key).unwrap().text = None;
        }
        let name = values.variables[&VariableKey::CompanyName]
            .text
            .clone()
            .unwrap();
        let document = values.variables[&VariableKey::CompanyDocument]
            .text
            .clone()
            .unwrap();
        assert_eq!(
            lines(RenderValues::Resolved(&values)),
            [
                name,
                format!("CPF/CNPJ: {document}"),
                "Telefone (64) 3000-0000".to_string(),
            ]
        );
        assert_eq!(
            crate::enterprise::services::document_snapshot::missing_labels(
                &definition,
                &values.variables
            ),
            [
                "Empresa › Inscrição estadual",
                "Empresa › Endereço completo"
            ]
        );
    }

    fn contract_definition(chips: Vec<Inline>) -> DocumentDefinition {
        DocumentDefinition {
            data_source: DataSource::PurchaseContract,
            partner_role: Some(
                crate::enterprise::value_objects::document_definition::PartnerRole::Seller,
            ),
            body: vec![paragraph(chips)],
            ..DocumentDefinition::empty()
        }
    }

    fn marked(key: VariableKey, bold: bool, italic: bool, underline: bool) -> Inline {
        Inline::Variable {
            key,
            marks: Marks {
                bold,
                italic,
                underline,
            },
        }
    }

    #[test]
    fn the_bracketed_group_takes_the_role_label_of_the_definition() {
        use crate::enterprise::value_objects::document_definition::PartnerRole;
        for (role, label) in [
            (PartnerRole::Seller, "Vendedor"),
            (PartnerRole::Buyer, "Comprador"),
            (PartnerRole::Producer, "Produtor"),
            (PartnerRole::Partner, "Parceiro"),
        ] {
            let definition = DocumentDefinition {
                data_source: DataSource::Partner,
                partner_role: Some(role),
                body: vec![paragraph(vec![
                    v(VariableKey::PartnerDocument),
                    v(VariableKey::ContractNumber),
                    v(VariableKey::DateToday),
                ])],
                ..DocumentDefinition::empty()
            };
            let tree = build_render_tree(&definition, RenderValues::Bracketed, &LIMITS);
            assert_eq!(
                runs(&tree, 0),
                [
                    plain(&format!("[{label} › CPF/CNPJ]"), true),
                    plain("[Contrato › Número]", true),
                    plain("[Data › Hoje]", true),
                ]
            );
        }
    }

    #[test]
    fn the_bracketed_mode_ignores_values_and_prints_every_chip_even_the_inapplicable() {
        let definition = contract_definition(vec![v(VariableKey::ContractPremiumPerSack)]);
        let tree = build_render_tree(&definition, RenderValues::Bracketed, &LIMITS);
        assert_eq!(
            runs(&tree, 0),
            [plain("[Contrato › Adicional por saca]", true)]
        );
    }

    #[test]
    fn the_resolved_mode_prints_text_line_feeds_blanks_and_nothing_with_the_chip_marks() {
        let definition = contract_definition(vec![
            marked(VariableKey::PartnerStateRegistration, true, false, true),
            marked(VariableKey::ContractPremiumPerSack, true, true, true),
            marked(VariableKey::ContractNotes, false, true, false),
        ]);
        let record = RecordPrint::Contract {
            contract: Box::new(ContractPrint {
                notes: Some("a\n\nb".to_string()),
                ..contract_004()
            }),
            partner: Some(
                crate::enterprise::value_objects::print_sources::PartnerPrint {
                    state_registration: None,
                    ..joao()
                },
            ),
        };
        let values = issued(&definition, &record, CheckedFreeValues::default());
        let tree = build_render_tree(&definition, RenderValues::Resolved(&values), &LIMITS);
        let italic = |text: &str| Run::Text {
            text: text.to_string(),
            bold: false,
            italic: true,
            underline: false,
            highlight: false,
        };
        assert_eq!(
            runs(&tree, 0),
            [
                Run::Blank {
                    bold: true,
                    italic: false,
                    underline: true
                },
                italic("a"),
                Run::Break,
                Run::Break,
                italic("b"),
            ]
        );
    }

    #[test]
    fn a_chip_without_a_frozen_value_prints_a_blank_in_the_resolved_mode() {
        let definition = contract_definition(vec![v(VariableKey::CompanyName), f("f_naoexist")]);
        let values = DocumentValues {
            record: None,
            today: day(2026, 12, 21),
            variables: std::collections::BTreeMap::new(),
            free_fields: std::collections::BTreeMap::new(),
        };
        let tree = build_render_tree(&definition, RenderValues::Resolved(&values), &LIMITS);
        let blank = Run::Blank {
            bold: false,
            italic: false,
            underline: false,
        };
        assert_eq!(runs(&tree, 0), [blank.clone(), blank]);
    }

    #[test]
    fn a_long_text_free_value_becomes_runs_and_breaks_and_a_filled_chip_is_not_highlighted() {
        let definition = DocumentDefinition {
            free_fields: vec![free_field(
                "f_observac",
                "Obs",
                FreeFieldType::LongText { max_chars: 100 },
                false,
            )],
            body: vec![paragraph(vec![f("f_observac")])],
            ..DocumentDefinition::empty()
        };
        let mut free = CheckedFreeValues::default();
        free.values.insert(
            FreeFieldId::parse("f_observac").unwrap(),
            FreeValue::Text("um\ndois".to_string()),
        );
        let values = issued(&definition, &RecordPrint::None, free);
        let tree = build_render_tree(&definition, RenderValues::Resolved(&values), &LIMITS);
        assert_eq!(
            runs(&tree, 0),
            [plain("um", false), Run::Break, plain("dois", false)]
        );
    }

    #[test]
    fn signature_chips_resolve_without_marks_and_the_tree_stays_whole() {
        let definition = ac_71(DataSource::PurchaseContract);
        let record = RecordPrint::Contract {
            contract: Box::new(contract_004()),
            partner: Some(joao()),
        };
        let values = issued(&definition, &record, CheckedFreeValues::default());
        let bounded = build_render_tree(&definition, RenderValues::Resolved(&values), &LIMITS);
        assert_eq!(bounded.cut_reason(), None);
        let tree = bounded.into_whole().unwrap();
        let signatures = tree.signatures().unwrap();
        assert_eq!(signatures[0].caption, [plain("João da Silva", false)]);
        assert_eq!(
            signatures[1].caption,
            [plain("Cerealista Rio Verde Ltda.", false)]
        );
    }

    #[test]
    fn eleven_pages_of_page_breaks_are_cut_in_both_modes() {
        let mut definition = DocumentDefinition::empty();
        definition.body = vec![paragraph(vec![t("x")])];
        for _ in 0..10 {
            definition.body.push(BodyBlock::PageBreak);
        }
        let record = RecordPrint::None;
        let values = issued(&definition, &record, CheckedFreeValues::default());
        for mode in [RenderValues::Bracketed, RenderValues::Resolved(&values)] {
            let bounded = build_render_tree(&definition, mode, &LIMITS);
            assert_eq!(bounded.cut_reason(), Some(CutReason::PageBreaks));
            assert_eq!(bounded.tree().blocks().len(), 10);
        }
    }
}

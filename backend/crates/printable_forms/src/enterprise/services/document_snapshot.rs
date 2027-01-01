use std::collections::BTreeMap;

use chrono::NaiveDate;
use shared_kernel::PathMessage;
use shared_kernel::text::normalize_for_search;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

use super::document_validation::unprintable_offset;
use super::free_values::{CheckedFreeValues, normalize_line_feeds, printed_text};
use crate::enterprise::format;
use crate::enterprise::value_objects::document_catalog::DocumentCatalog;
use crate::enterprise::value_objects::document_definition::{Chip, DataSource, DocumentDefinition};
use crate::enterprise::value_objects::document_values::{
    DocumentValues, FrozenFreeField, RecordRef, ResolvedVariable,
};
use crate::enterprise::value_objects::print_sources::{
    Commission, CompanyPrint, ContractKind, ContractPrint, PaymentModality, Pricing, RecordPrint,
};
use crate::enterprise::value_objects::variable_key::{VariableGroup, VariableKey};

pub const UNPRINTABLE_REGISTER: &str =
    "O nome cadastrado tem caracteres que não podem ser impressos. Corrija o cadastro.";
const TO_BE_FIXED: &str = "a fixar";
const BOARD_PRICE: &str = "Lousa do dia";
const NO_QUANTITY: &str = "—";

#[derive(Debug, Clone, Copy)]
pub struct PrintContext<'a> {
    pub company: &'a CompanyPrint,
    pub record: &'a RecordPrint,
    pub today: NaiveDate,
    pub number: Option<i64>,
}

enum Printed {
    Blank,
    Nothing,
    Text(String),
}

fn optional(value: Option<String>) -> Printed {
    value.map_or(Printed::Blank, Printed::Text)
}

pub fn clean_registered(text: &str) -> Option<String> {
    let cleaned: String = normalize_line_feeds(text)
        .chars()
        .filter_map(|character| match character {
            '\n' => Some('\n'),
            '\t' => Some(' '),
            other
                if matches!(
                    other.general_category(),
                    GeneralCategory::Control
                        | GeneralCategory::Format
                        | GeneralCategory::LineSeparator
                        | GeneralCategory::ParagraphSeparator
                ) =>
            {
                None
            }
            other => Some(other),
        })
        .collect();
    (!cleaned.trim().is_empty()).then_some(cleaned)
}

fn company_text(key: VariableKey, company: &CompanyPrint) -> Printed {
    let fiscal = company.fiscal.as_ref();
    let address = fiscal.and_then(|fiscal| fiscal.address.as_ref());
    match key {
        VariableKey::CompanyName => Printed::Text(company.name.clone()),
        VariableKey::CompanyDocument => Printed::Text(format::document(&company.document)),
        VariableKey::CompanyLegalName => Printed::Text(
            fiscal.map_or_else(|| company.name.clone(), |fiscal| fiscal.legal_name.clone()),
        ),
        VariableKey::CompanyTradeName => {
            optional(fiscal.and_then(|fiscal| fiscal.trade_name.clone()))
        }
        VariableKey::CompanyStateRegistration => {
            optional(fiscal.map(|fiscal| fiscal.state_registration.clone()))
        }
        VariableKey::CompanyAddress => optional(address.map(format::address)),
        VariableKey::CompanyCity => optional(address.map(|address| address.city().to_string())),
        VariableKey::CompanyState => optional(address.map(|address| address.state().to_string())),
        VariableKey::CompanyZip => optional(address.map(|address| format::zip(address.zip()))),
        _ => Printed::Nothing,
    }
}

fn partner_text(key: VariableKey, record: &RecordPrint) -> Printed {
    if matches!(record, RecordPrint::None) {
        return Printed::Nothing;
    }
    let Some(partner) = record.partner() else {
        return Printed::Blank;
    };
    let address = partner.address.as_ref();
    match key {
        VariableKey::PartnerName => Printed::Text(partner.name.clone()),
        VariableKey::PartnerDocument => optional(partner.document.as_ref().map(format::document)),
        VariableKey::PartnerStateRegistration => optional(partner.state_registration.clone()),
        VariableKey::PartnerAddress => optional(address.map(format::address)),
        VariableKey::PartnerCity => optional(address.map(|address| address.city().to_string())),
        VariableKey::PartnerState => optional(address.map(|address| address.state().to_string())),
        VariableKey::PartnerZip => optional(address.map(|address| format::zip(address.zip()))),
        VariableKey::PartnerPhone => optional(partner.phone.as_ref().map(format::phone)),
        _ => Printed::Nothing,
    }
}

fn payment_condition(contract: &ContractPrint) -> String {
    let event = match (contract.kind, contract.pricing) {
        (ContractKind::Sale, Pricing::ToBeFixed) => "fixação",
        _ => "entrega",
    };
    let after = |prefix: &str, event: &str, days: Option<u32>| match days {
        Some(0) => format!("{prefix}, no dia de cada {event}"),
        Some(days) => format!("{prefix}, {} após cada {event}", format::days(days)),
        None => prefix.to_string(),
    };
    match contract.payment_modality {
        PaymentModality::Term => match contract.payment_due_on {
            Some(due) => format!("A prazo, com vencimento em {}", format::date(due)),
            None => after("A prazo", event, contract.payment_term_days),
        },
        PaymentModality::OnFixation => after("Por fixação", "fixação", contract.payment_term_days),
        PaymentModality::OnDelivery => "Sobre rodas".to_string(),
    }
}

fn commission(commission: Commission) -> String {
    match commission {
        Commission::PerSack { cents } => format!("{} por saca", format::money(cents)),
        Commission::Percentage { hundredths } => format!(
            "{} do valor de cada entrega",
            format::percentage_hundredths(hundredths)
        ),
        Commission::Fixed { cents } => format!("{} pelo contrato", format::money(cents)),
    }
}

fn price(contract: &ContractPrint, words: bool) -> Printed {
    match contract.pricing {
        Pricing::ToBeFixed => Printed::Text(TO_BE_FIXED.to_string()),
        Pricing::BoardPrice => Printed::Text(BOARD_PRICE.to_string()),
        Pricing::Fixed { price_per_sack } if words => {
            Printed::Text(format::money_words(price_per_sack.unsigned_abs()))
        }
        Pricing::Fixed { price_per_sack } => Printed::Text(format::money(price_per_sack)),
    }
}

fn total(contract: &ContractPrint, words: bool) -> Printed {
    match (contract.pricing, contract.total_value) {
        (Pricing::ToBeFixed, _) => Printed::Text(TO_BE_FIXED.to_string()),
        (_, Some(cents)) if words => Printed::Text(format::money_words(cents.unsigned_abs())),
        (_, Some(cents)) => Printed::Text(format::money(cents)),
        (_, None) => Printed::Blank,
    }
}

fn quantity(contract: &ContractPrint, text: fn(i64) -> String) -> Printed {
    Printed::Text(
        contract
            .quantity_grams
            .map_or_else(|| NO_QUANTITY.to_string(), text),
    )
}

fn contract_text(key: VariableKey, record: &RecordPrint) -> Printed {
    let Some(contract) = record.contract() else {
        return Printed::Nothing;
    };
    match key {
        VariableKey::ContractNumber => optional(contract.number.clone()),
        VariableKey::ContractDate => {
            Printed::Text(format::date(format::brasilia_date(contract.created_at)))
        }
        VariableKey::ContractProduct => optional(contract.product_name.clone()),
        VariableKey::ContractHarvest => optional(contract.harvest_name.clone()),
        VariableKey::ContractQuantitySacks => quantity(contract, format::sacks),
        VariableKey::ContractQuantityKg => quantity(contract, format::kilograms),
        VariableKey::ContractQuantityOrValue => match contract.quantity_grams {
            Some(grams) => Printed::Text(format::sacks(grams)),
            None => total(contract, false),
        },
        VariableKey::ContractPricing => Printed::Text(
            match contract.pricing {
                Pricing::Fixed { .. } => "Preço fixo",
                Pricing::ToBeFixed => "A fixar",
                Pricing::BoardPrice => BOARD_PRICE,
            }
            .to_string(),
        ),
        VariableKey::ContractPricePerSack => price(contract, false),
        VariableKey::ContractPricePerSackWords => price(contract, true),
        VariableKey::ContractTotal => total(contract, false),
        VariableKey::ContractTotalWords => total(contract, true),
        VariableKey::ContractPremiumPerSack => {
            match (contract.kind, contract.pricing, contract.premium_per_sack) {
                (ContractKind::Purchase, Pricing::ToBeFixed, Some(cents))
                | (_, Pricing::BoardPrice, Some(cents)) => {
                    Printed::Text(format!("{} por saca", format::money(cents)))
                }
                _ => Printed::Nothing,
            }
        }
        VariableKey::ContractPaymentModality => Printed::Text(
            match contract.payment_modality {
                PaymentModality::Term => "A prazo",
                PaymentModality::OnFixation => "Por fixação",
                PaymentModality::OnDelivery => "Sobre rodas",
            }
            .to_string(),
        ),
        VariableKey::ContractPaymentCondition => Printed::Text(payment_condition(contract)),
        VariableKey::ContractPaymentTermDays => {
            match (contract.payment_modality, contract.payment_term_days) {
                (PaymentModality::Term | PaymentModality::OnFixation, Some(days)) => {
                    Printed::Text(days.to_string())
                }
                _ => Printed::Nothing,
            }
        }
        VariableKey::ContractPaymentDueOn => contract
            .payment_due_on
            .map_or(Printed::Nothing, |due| Printed::Text(format::date(due))),
        VariableKey::ContractDeliveryFrom => Printed::Text(format::date(contract.delivery_from)),
        VariableKey::ContractDeliveryUntil => Printed::Text(format::date(contract.delivery_until)),
        VariableKey::ContractDeliveryPeriod => Printed::Text(format!(
            "de {} a {}",
            format::date(contract.delivery_from),
            format::date(contract.delivery_until)
        )),
        VariableKey::ContractNotes => optional(contract.notes.clone()),
        VariableKey::ContractBroker => contract
            .brokerage
            .as_ref()
            .map_or(Printed::Nothing, |brokerage| {
                optional(brokerage.broker_name.clone())
            }),
        VariableKey::ContractBrokerCommission => contract
            .brokerage
            .as_ref()
            .map_or(Printed::Nothing, |brokerage| {
                Printed::Text(commission(brokerage.commission))
            }),
        _ => Printed::Nothing,
    }
}

fn printed(key: VariableKey, context: &PrintContext<'_>) -> Printed {
    match key.group() {
        VariableGroup::Company => company_text(key, context.company),
        VariableGroup::Partner => partner_text(key, context.record),
        VariableGroup::Contract => contract_text(key, context.record),
        VariableGroup::Date | VariableGroup::Document => match key {
            VariableKey::DateTodayWords => Printed::Text(format::date_words(context.today)),
            VariableKey::DocumentNumber => Printed::Text(format::document_number(context.number)),
            _ => Printed::Text(format::date(context.today)),
        },
    }
}

pub fn variable_text(key: VariableKey, context: &PrintContext<'_>) -> Option<String> {
    match printed(key, context) {
        Printed::Blank => None,
        Printed::Nothing => Some(String::new()),
        Printed::Text(text) => clean_registered(&text),
    }
}

pub fn resolve_variables(
    definition: &DocumentDefinition,
    context: &PrintContext<'_>,
    covers: &dyn Fn(&str) -> Option<usize>,
) -> Result<BTreeMap<VariableKey, ResolvedVariable>, Vec<PathMessage>> {
    let catalog = DocumentCatalog::CURRENT;
    let mut variables = BTreeMap::new();
    let mut errors = Vec::new();
    for (_, chip) in definition.chips() {
        let Chip::Variable(key) = chip else {
            continue;
        };
        if variables.contains_key(&key) {
            continue;
        }
        let text = variable_text(key, context);
        if text.as_deref().is_some_and(|text| {
            text.split('\n')
                .any(|line| unprintable_offset(line, covers).is_some())
        }) {
            errors.push(PathMessage::new(
                format!("variables.{}", key.as_str()),
                UNPRINTABLE_REGISTER,
            ));
        }
        variables.insert(
            key,
            ResolvedVariable {
                group: catalog
                    .group_label(key, definition.partner_role)
                    .to_string(),
                label: catalog
                    .variable(key)
                    .map(|variable| variable.label)
                    .unwrap_or_default()
                    .to_string(),
                text,
            },
        );
    }
    if errors.is_empty() {
        Ok(variables)
    } else {
        Err(errors)
    }
}

fn record_ref(source: DataSource, record: &RecordPrint) -> Option<RecordRef> {
    match (source, record) {
        (DataSource::None, _) | (_, RecordPrint::None) => None,
        (_, RecordPrint::Partner(partner)) => Some(RecordRef {
            source,
            id: partner.id,
            label: partner.name.clone(),
        }),
        (_, RecordPrint::Contract { contract, partner }) => {
            let number = contract
                .number
                .as_deref()
                .map(str::trim)
                .filter(|number| !number.is_empty())
                .map_or_else(
                    || "Contrato sem número".to_string(),
                    |number| format!("Contrato {number}"),
                );
            let label = match partner {
                Some(partner) => format!("{number} · {}", partner.name),
                None => number,
            };
            Some(RecordRef {
                source,
                id: contract.id,
                label,
            })
        }
    }
}

pub fn freeze(
    definition: &DocumentDefinition,
    context: &PrintContext<'_>,
    variables: BTreeMap<VariableKey, ResolvedVariable>,
    free_values: &CheckedFreeValues,
) -> DocumentValues {
    let free_fields = definition
        .free_fields
        .iter()
        .map(|field| {
            let value = free_values.values.get(&field.id).cloned();
            let text = value
                .as_ref()
                .map(|value| printed_text(value, field.field_type));
            (
                field.id.clone(),
                FrozenFreeField {
                    label: field.label.clone(),
                    field_type: field.field_type.key(),
                    value,
                    text,
                },
            )
        })
        .collect();
    DocumentValues {
        record: record_ref(definition.data_source, context.record),
        today: context.today,
        variables,
        free_fields,
    }
}

pub fn search_text(record: &RecordPrint, values: &DocumentValues) -> String {
    let partner = record.partner();
    let parts = [
        partner.map(|partner| partner.name.clone()),
        partner
            .filter(|_| values.variables.contains_key(&VariableKey::PartnerDocument))
            .and_then(|partner| {
                partner
                    .document
                    .as_ref()
                    .map(|document| document.as_str().to_string())
            }),
        record
            .contract()
            .and_then(|contract| contract.number.clone()),
    ]
    .into_iter()
    .flatten()
    .chain(
        values
            .free_fields
            .values()
            .filter_map(|field| field.text.clone()),
    );
    parts
        .map(|part| normalize_for_search(&part))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn missing_labels(
    definition: &DocumentDefinition,
    variables: &BTreeMap<VariableKey, ResolvedVariable>,
) -> Vec<String> {
    let mut labels: Vec<String> = Vec::new();
    for (_, chip) in definition.chips() {
        let Chip::Variable(key) = chip else {
            continue;
        };
        if let Some(variable) = variables
            .get(&key)
            .filter(|variable| variable.text.is_none())
        {
            let label = format!("{} › {}", variable.group, variable.label);
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
    }
    labels
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rust_decimal::Decimal;
    use shared_kernel::value_objects::Phone;

    use super::*;
    use crate::enterprise::services::fixtures::*;
    use crate::enterprise::services::free_values::{
        CheckedFreeValues, FreeValueInput, check_free_values,
    };
    use crate::enterprise::value_objects::document_definition::{FreeFieldId, PartnerRole};
    use crate::enterprise::value_objects::document_values::FreeValue;
    use crate::enterprise::value_objects::print_sources::{Brokerage, PartnerPrint};
    use crate::enterprise::value_objects::template_limits::TemplateLimits;
    use VariableKey::*;

    fn covered(_: &str) -> Option<usize> {
        None
    }

    fn text_of(key: VariableKey, company: &CompanyPrint, record: &RecordPrint) -> Option<String> {
        variable_text(
            key,
            &PrintContext {
                company,
                record,
                today: day(2026, 12, 21),
                number: Some(1),
            },
        )
    }

    fn contract(contract: ContractPrint, partner: PartnerPrint) -> RecordPrint {
        RecordPrint::Contract {
            contract: Box::new(contract),
            partner: Some(partner),
        }
    }

    fn texts(
        definition: &DocumentDefinition,
        company: &CompanyPrint,
        record: &RecordPrint,
    ) -> BTreeMap<&'static str, Option<String>> {
        resolve_variables(
            definition,
            &PrintContext {
                company,
                record,
                today: day(2026, 12, 21),
                number: Some(1),
            },
            &covered,
        )
        .unwrap()
        .into_iter()
        .map(|(key, variable)| (key.as_str(), variable.text))
        .collect()
    }

    fn some(text: &str) -> Option<String> {
        Some(text.to_string())
    }

    #[test]
    fn resolves_the_ac_71_contract_004_as_printed() {
        let record = contract(contract_004(), joao());
        let resolved = texts(
            &ac_71(DataSource::PurchaseContract),
            &company(true),
            &record,
        );
        let expected: BTreeMap<&str, Option<String>> = [
            ("contract.number", some("004/2026")),
            ("partner.name", some("João da Silva")),
            ("partner.document", some("529.982.247-25")),
            ("partner.state_registration", some("987654321")),
            (
                "partner.address",
                some("Rua das Palmeiras, 100, Centro, Rio Verde/GO, CEP 75901-000"),
            ),
            ("company.legal_name", some("Cerealista Rio Verde Ltda.")),
            ("company.document", some("11.222.333/0001-81")),
            ("contract.quantity_sacks", some("1.000,00 sc")),
            ("contract.quantity_kg", some("60.000 kg")),
            ("contract.product", some("Soja")),
            ("contract.harvest", some("2026/27")),
            ("contract.price_per_sack", some("R$ 120,00")),
            ("contract.price_per_sack_words", some("cento e vinte reais")),
            ("contract.total", some("R$ 120.000,00")),
            ("contract.total_words", some("cento e vinte mil reais")),
            (
                "contract.delivery_period",
                some("de 01/02/2027 a 31/03/2027"),
            ),
            (
                "contract.payment_condition",
                some("A prazo, 30 dias após cada entrega"),
            ),
            ("company.city", some("Rio Verde")),
            ("date.today_words", some("21 de dezembro de 2026")),
        ]
        .into_iter()
        .collect();
        assert_eq!(resolved, expected);
    }

    #[test]
    fn contract_005_prints_lines_for_missing_registers_and_a_fixar_for_prices() {
        let record = contract(contract_005(), agro_boa_safra());
        let definition = ac_71(DataSource::PurchaseContract);
        let resolved = texts(&definition, &company(true), &record);
        assert_eq!(resolved["partner.document"], some("11.222.333/0001-81"));
        assert_eq!(resolved["partner.state_registration"], None);
        assert_eq!(resolved["contract.quantity_sacks"], some("500,00 sc"));
        for key in [
            "contract.price_per_sack",
            "contract.price_per_sack_words",
            "contract.total",
            "contract.total_words",
        ] {
            assert_eq!(resolved[key], some("a fixar"), "{key}");
        }
        let variables = resolve_variables(
            &definition,
            &PrintContext {
                company: &company(true),
                record: &record,
                today: day(2026, 12, 21),
                number: None,
            },
            &covered,
        )
        .unwrap();
        assert_eq!(
            missing_labels(&definition, &variables),
            [
                "Vendedor › Inscrição estadual",
                "Vendedor › Endereço completo"
            ]
        );
    }

    #[test]
    fn a_sale_contract_names_the_partner_group_comprador() {
        let mut sale = contract_004();
        sale.kind = ContractKind::Sale;
        let definition = ac_71(DataSource::SaleContract);
        let variables = resolve_variables(
            &definition,
            &PrintContext {
                company: &company(true),
                record: &contract(sale, joao()),
                today: day(2026, 12, 21),
                number: None,
            },
            &covered,
        )
        .unwrap();
        assert_eq!(variables[&PartnerDocument].group, "Comprador");
        assert_eq!(variables[&PartnerDocument].label, "CPF/CNPJ");
        assert_eq!(variables[&ContractNumber].group, "Contrato");
    }

    #[test]
    fn without_a_fiscal_profile_the_legal_name_is_the_company_name_and_the_rest_is_blank() {
        let company = company(false);
        let record = RecordPrint::None;
        assert_eq!(
            text_of(CompanyLegalName, &company, &record),
            some("Cerealista Rio Verde")
        );
        for key in [
            CompanyTradeName,
            CompanyStateRegistration,
            CompanyAddress,
            CompanyCity,
            CompanyState,
            CompanyZip,
        ] {
            assert_eq!(text_of(key, &company, &record), None, "{}", key.as_str());
        }
        assert_eq!(
            text_of(CompanyTradeName, &self::company(true), &record),
            None
        );
        assert_eq!(
            text_of(CompanyZip, &self::company(true), &record),
            some("75901-000")
        );
    }

    #[test]
    fn a_partner_without_document_ie_address_or_phone_prints_lines() {
        let partner = PartnerPrint {
            document: None,
            address: None,
            phone: None,
            state_registration: Some("   ".to_string()),
            ..joao()
        };
        let record = RecordPrint::Partner(partner);
        for key in [
            PartnerDocument,
            PartnerStateRegistration,
            PartnerAddress,
            PartnerCity,
            PartnerState,
            PartnerZip,
            PartnerPhone,
        ] {
            assert_eq!(
                text_of(key, &company(true), &record),
                None,
                "{}",
                key.as_str()
            );
        }
        assert_eq!(
            text_of(PartnerPhone, &company(true), &RecordPrint::Partner(joao())),
            some("(64) 99999-1234")
        );
        assert_eq!(
            text_of(
                PartnerPhone,
                &company(true),
                &RecordPrint::Partner(PartnerPrint {
                    phone: Some(Phone::new("6433332222").unwrap()),
                    ..joao()
                })
            ),
            some("(64) 3333-2222")
        );
    }

    #[test]
    fn what_does_not_apply_prints_nothing() {
        let record = contract(contract_004(), joao());
        for key in [
            ContractPremiumPerSack,
            ContractPaymentDueOn,
            ContractBroker,
            ContractBrokerCommission,
        ] {
            assert_eq!(
                text_of(key, &company(true), &record),
                some(""),
                "{}",
                key.as_str()
            );
        }
        assert_eq!(
            text_of(ContractPaymentTermDays, &company(true), &record),
            some("30")
        );
    }

    #[test]
    fn a_contract_without_number_or_notes_and_a_removed_harvest_print_lines() {
        let record = contract(
            ContractPrint {
                number: None,
                notes: Some(" ".to_string()),
                harvest_name: None,
                ..contract_004()
            },
            joao(),
        );
        for key in [ContractNumber, ContractNotes, ContractHarvest] {
            assert_eq!(
                text_of(key, &company(true), &record),
                None,
                "{}",
                key.as_str()
            );
        }
    }

    #[test]
    fn a_contract_by_value_prints_its_value_and_no_quantity() {
        let at_the_lousa = ContractPrint {
            quantity_grams: None,
            pricing: Pricing::BoardPrice,
            premium_per_sack: Some(200),
            total_value: Some(10_000_000),
            ..contract_004()
        };
        let fixed = ContractPrint {
            pricing: contract_004().pricing,
            ..at_the_lousa.clone()
        };
        let sale = ContractPrint {
            kind: ContractKind::Sale,
            ..at_the_lousa.clone()
        };
        for (print, pricing, price, words, premium) in [
            (
                sale,
                "Lousa do dia",
                "Lousa do dia",
                "Lousa do dia",
                "R$ 2,00 por saca",
            ),
            (
                at_the_lousa,
                "Lousa do dia",
                "Lousa do dia",
                "Lousa do dia",
                "R$ 2,00 por saca",
            ),
            (fixed, "Preço fixo", "R$ 120,00", "cento e vinte reais", ""),
        ] {
            let record = contract(print, joao());
            for (key, text) in [
                (ContractQuantitySacks, "—"),
                (ContractQuantityKg, "—"),
                (ContractQuantityOrValue, "R$ 100.000,00"),
                (ContractTotal, "R$ 100.000,00"),
                (ContractTotalWords, "cem mil reais"),
                (ContractPricing, pricing),
                (ContractPricePerSack, price),
                (ContractPricePerSackWords, words),
                (ContractPremiumPerSack, premium),
            ] {
                assert_eq!(
                    text_of(key, &company(true), &record),
                    some(text),
                    "{}",
                    key.as_str()
                );
            }
        }
        assert_eq!(
            text_of(
                ContractQuantityOrValue,
                &company(true),
                &contract(contract_005(), joao())
            ),
            some("500,00 sc")
        );
    }

    #[test]
    fn the_premium_prints_on_a_purchase_a_fixar_only_zero_included() {
        let purchase = ContractPrint {
            premium_per_sack: Some(0),
            ..contract_005()
        };
        assert_eq!(
            text_of(
                ContractPremiumPerSack,
                &company(true),
                &contract(purchase.clone(), joao())
            ),
            some("R$ 0,00 por saca")
        );
        let with_premium = ContractPrint {
            premium_per_sack: Some(200),
            ..purchase.clone()
        };
        assert_eq!(
            text_of(
                ContractPremiumPerSack,
                &company(true),
                &contract(with_premium, joao())
            ),
            some("R$ 2,00 por saca")
        );
        let sale = ContractPrint {
            kind: ContractKind::Sale,
            premium_per_sack: Some(200),
            ..purchase
        };
        assert_eq!(
            text_of(
                ContractPremiumPerSack,
                &company(true),
                &contract(sale, joao())
            ),
            some("")
        );
    }

    #[test]
    fn writes_each_payment_condition() {
        let condition = |modality, days, due, kind, pricing| {
            let record = contract(
                ContractPrint {
                    payment_modality: modality,
                    payment_term_days: days,
                    payment_due_on: due,
                    kind,
                    pricing,
                    ..contract_004()
                },
                joao(),
            );
            text_of(ContractPaymentCondition, &company(true), &record).unwrap()
        };
        let fixed = Pricing::Fixed { price_per_sack: 1 };
        use ContractKind::{Purchase, Sale};
        use PaymentModality::{OnDelivery, OnFixation, Term};
        assert_eq!(
            condition(Term, Some(1), None, Purchase, fixed),
            "A prazo, 1 dia após cada entrega"
        );
        assert_eq!(
            condition(Term, Some(0), None, Purchase, fixed),
            "A prazo, no dia de cada entrega"
        );
        assert_eq!(
            condition(Term, Some(30), None, Sale, Pricing::ToBeFixed),
            "A prazo, 30 dias após cada fixação"
        );
        assert_eq!(
            condition(Term, None, Some(day(2027, 3, 15)), Purchase, fixed),
            "A prazo, com vencimento em 15/03/2027"
        );
        assert_eq!(
            condition(OnFixation, Some(5), None, Sale, Pricing::ToBeFixed),
            "Por fixação, 5 dias após cada fixação"
        );
        assert_eq!(
            condition(OnFixation, Some(0), None, Sale, Pricing::ToBeFixed),
            "Por fixação, no dia de cada fixação"
        );
        assert_eq!(
            condition(OnDelivery, None, None, Purchase, fixed),
            "Sobre rodas"
        );
    }

    #[test]
    fn writes_the_payment_modality_and_the_due_date() {
        let record = contract(
            ContractPrint {
                payment_due_on: Some(day(2027, 3, 15)),
                payment_term_days: None,
                ..contract_004()
            },
            joao(),
        );
        assert_eq!(
            text_of(ContractPaymentModality, &company(true), &record),
            some("A prazo")
        );
        assert_eq!(
            text_of(ContractPaymentDueOn, &company(true), &record),
            some("15/03/2027")
        );
        assert_eq!(
            text_of(ContractPaymentTermDays, &company(true), &record),
            some("")
        );
        assert_eq!(
            text_of(ContractPricing, &company(true), &record),
            some("Preço fixo")
        );
        assert_eq!(
            text_of(ContractDate, &company(true), &record),
            some("05/12/2026")
        );
    }

    #[test]
    fn writes_the_broker_and_each_commission() {
        let with = |broker_name: Option<&str>, commission| {
            contract(
                ContractPrint {
                    brokerage: Some(Brokerage {
                        broker_id: None,
                        broker_name: broker_name.map(str::to_string),
                        commission,
                    }),
                    ..contract_004()
                },
                joao(),
            )
        };
        let record = with(Some("Cassio Corretor"), Commission::PerSack { cents: 10 });
        assert_eq!(
            text_of(ContractBroker, &company(true), &record),
            some("Cassio Corretor")
        );
        assert_eq!(
            text_of(ContractBrokerCommission, &company(true), &record),
            some("R$ 0,10 por saca")
        );
        assert_eq!(
            text_of(
                ContractBrokerCommission,
                &company(true),
                &with(None, Commission::Percentage { hundredths: 50 })
            ),
            some("0,5% do valor de cada entrega")
        );
        assert_eq!(
            text_of(
                ContractBrokerCommission,
                &company(true),
                &with(None, Commission::Fixed { cents: 50_000 })
            ),
            some("R$ 500,00 pelo contrato")
        );
        assert_eq!(
            text_of(
                ContractBroker,
                &company(true),
                &with(None, Commission::Fixed { cents: 1 })
            ),
            None
        );
    }

    #[test]
    fn registered_text_keeps_line_feeds_turns_tabs_into_spaces_and_drops_invisible_characters() {
        let record = contract(
            ContractPrint {
                notes: Some("Linha 1\r\nLinha\t2\u{200B}".to_string()),
                ..contract_004()
            },
            joao(),
        );
        assert_eq!(
            text_of(ContractNotes, &company(true), &record),
            some("Linha 1\nLinha 2")
        );
        assert_eq!(clean_registered("\u{200B} \t"), None);
    }

    #[test]
    fn a_registered_value_the_fonts_cannot_draw_refuses_on_its_variable() {
        let partner = PartnerPrint {
            name: "João 😀".to_string(),
            ..joao()
        };
        let emoji = |value: &str| value.chars().position(|character| character == '😀');
        let refused = resolve_variables(
            &ac_71(DataSource::PurchaseContract),
            &PrintContext {
                company: &company(true),
                record: &contract(contract_004(), partner),
                today: day(2026, 12, 21),
                number: None,
            },
            &emoji,
        )
        .unwrap_err();
        assert_eq!(
            refused,
            [PathMessage::new(
                "variables.partner.name",
                UNPRINTABLE_REGISTER
            )]
        );
    }

    #[test]
    fn keeps_only_the_variables_the_version_uses_with_today_and_the_number() {
        let definition = ac_72();
        let context = PrintContext {
            company: &company(true),
            record: &RecordPrint::Partner(joao()),
            today: day(2026, 12, 21),
            number: Some(1),
        };
        let variables = resolve_variables(&definition, &context, &covered).unwrap();
        let keys: Vec<&str> = variables.keys().map(|key| key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "company.name",
                "company.city",
                "partner.name",
                "partner.document",
                "partner.state_registration",
                "partner.address",
                "partner.phone",
                "date.today",
                "document.number",
            ]
        );
        assert_eq!(variables[&DocumentNumber].text, some("Nº 0001"));
        assert_eq!(variables[&DateToday].text, some("21/12/2026"));
        assert_eq!(variables[&PartnerName].group, "Produtor");
        let preview = PrintContext {
            number: None,
            ..context
        };
        assert_eq!(variable_text(DocumentNumber, &preview), some("Nº ____"));
    }

    fn ac_72_values(definition: &DocumentDefinition) -> CheckedFreeValues {
        let inputs: BTreeMap<String, FreeValueInput> = [
            ("f_produtox", FreeValueInput::Text("Soja".to_string())),
            ("f_qtdsacas", FreeValueInput::Text("350.5".to_string())),
            ("f_precosca", FreeValueInput::Integer(11_850)),
            ("f_dataentr", FreeValueInput::Text("2026-12-22".to_string())),
            ("f_formapag", FreeValueInput::Text("À vista".to_string())),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
        check_free_values(
            definition,
            &inputs,
            &TemplateLimits::CURRENT.document,
            &covered,
        )
        .unwrap()
    }

    #[test]
    fn freezes_the_ac_72_document_with_every_free_field() {
        let definition = ac_72();
        let maria = PartnerPrint {
            name: "Maria Souza".to_string(),
            phone: None,
            ..joao()
        };
        let record = RecordPrint::Partner(maria);
        let context = PrintContext {
            company: &company(true),
            record: &record,
            today: day(2026, 12, 21),
            number: Some(1),
        };
        let variables = resolve_variables(&definition, &context, &covered).unwrap();
        assert_eq!(
            missing_labels(&definition, &variables),
            ["Produtor › Telefone"]
        );
        let values = freeze(&definition, &context, variables, &ac_72_values(&definition));

        assert_eq!(
            values.record,
            Some(RecordRef {
                source: DataSource::Partner,
                id: joao().id,
                label: "Maria Souza".to_string(),
            })
        );
        assert_eq!(values.today, day(2026, 12, 21));
        let id = |value: &str| FreeFieldId::parse(value).unwrap();
        assert_eq!(values.free_fields.len(), 6);
        assert_eq!(values.free_fields[&id("f_qtdsacas")].text, some("350,5"));
        assert_eq!(
            values.free_fields[&id("f_qtdsacas")].value,
            Some(FreeValue::Number(Decimal::new(3_505, 1)))
        );
        assert_eq!(
            values.free_fields[&id("f_precosca")].text,
            some("R$ 118,50")
        );
        assert_eq!(
            values.free_fields[&id("f_dataentr")].text,
            some("22/12/2026")
        );
        let observations = &values.free_fields[&id("f_observac")];
        assert_eq!(
            (observations.value.clone(), observations.text.clone()),
            (None, None)
        );
        assert_eq!(observations.label, "Observações");
    }

    #[test]
    fn the_record_label_names_the_contract_and_its_partner() {
        let definition = ac_71(DataSource::PurchaseContract);
        let label = |record: RecordPrint| {
            freeze(
                &definition,
                &PrintContext {
                    company: &company(true),
                    record: &record,
                    today: day(2026, 12, 21),
                    number: None,
                },
                BTreeMap::new(),
                &CheckedFreeValues::default(),
            )
            .record
            .map(|record| record.label)
        };
        assert_eq!(
            label(contract(contract_004(), joao())),
            some("Contrato 004/2026 · João da Silva")
        );
        assert_eq!(
            label(contract(
                ContractPrint {
                    number: None,
                    ..contract_004()
                },
                joao()
            )),
            some("Contrato sem número · João da Silva")
        );
        let none = DocumentDefinition::empty();
        let values = freeze(
            &none,
            &PrintContext {
                company: &company(true),
                record: &RecordPrint::None,
                today: day(2026, 12, 21),
                number: None,
            },
            BTreeMap::new(),
            &CheckedFreeValues::default(),
        );
        assert_eq!(values.record, None);
    }

    #[test]
    fn search_text_holds_the_partner_name_the_printed_document_the_number_and_free_fields() {
        let definition = ac_72();
        let record = RecordPrint::Partner(joao());
        let context = PrintContext {
            company: &company(true),
            record: &record,
            today: day(2026, 12, 21),
            number: Some(1),
        };
        let variables = resolve_variables(&definition, &context, &covered).unwrap();
        let values = freeze(&definition, &context, variables, &ac_72_values(&definition));
        let text = search_text(&record, &values);
        assert_eq!(
            text,
            "joao da silva 52998224725 22122026 a vista r 11850 soja 3505"
        );
        for printed in ["palmeiras", "987654321", "99999", "rio verde"] {
            assert!(!text.contains(printed), "{printed}");
        }

        let contract_record = contract(contract_004(), joao());
        let empty = freeze(
            &ac_71(DataSource::PurchaseContract),
            &PrintContext {
                company: &company(true),
                record: &contract_record,
                today: day(2026, 12, 21),
                number: Some(1),
            },
            BTreeMap::new(),
            &CheckedFreeValues::default(),
        );
        assert_eq!(
            search_text(&contract_record, &empty),
            "joao da silva 0042026"
        );
    }

    #[test]
    fn search_text_holds_the_partner_document_only_when_the_version_prints_it() {
        let record = RecordPrint::Partner(joao());
        let context = PrintContext {
            company: &company(true),
            record: &record,
            today: day(2026, 12, 21),
            number: None,
        };
        let searched = |keys: &[VariableKey]| {
            let definition = DocumentDefinition {
                data_source: DataSource::Partner,
                partner_role: Some(PartnerRole::Partner),
                body: vec![paragraph(keys.iter().map(|key| v(*key)).collect())],
                ..DocumentDefinition::empty()
            };
            let variables = resolve_variables(&definition, &context, &covered).unwrap();
            let values = freeze(
                &definition,
                &context,
                variables,
                &CheckedFreeValues::default(),
            );
            search_text(&record, &values)
        };
        assert_eq!(searched(&[PartnerName]), "joao da silva");
        assert_eq!(
            searched(&[PartnerName, PartnerDocument]),
            "joao da silva 52998224725"
        );
        assert_eq!(searched(&[PartnerPhone]), "joao da silva");
    }

    #[test]
    fn missing_labels_follow_body_order_without_repeats() {
        let mut definition = ac_71(DataSource::PurchaseContract);
        definition.partner_role = Some(PartnerRole::Seller);
        let record = contract(contract_005(), agro_boa_safra());
        let context = PrintContext {
            company: &company(false),
            record: &record,
            today: day(2026, 12, 21),
            number: None,
        };
        let variables = resolve_variables(&definition, &context, &covered).unwrap();
        assert_eq!(
            missing_labels(&definition, &variables),
            [
                "Vendedor › Inscrição estadual",
                "Vendedor › Endereço completo",
                "Empresa › Cidade",
            ]
        );
    }

    #[test]
    fn every_kind_of_blank_register_is_null_and_never_an_empty_string() {
        for blank in ["", "   ", "\t", "\u{200B}", "\u{A0}", " \u{200B}\t\r\n "] {
            let partner = PartnerPrint {
                state_registration: Some(blank.to_string()),
                ..joao()
            };
            let record = contract(
                ContractPrint {
                    notes: Some(blank.to_string()),
                    number: Some(blank.to_string()),
                    harvest_name: Some(blank.to_string()),
                    product_name: Some(blank.to_string()),
                    ..contract_004()
                },
                partner,
            );
            for key in [
                PartnerStateRegistration,
                ContractNotes,
                ContractNumber,
                ContractHarvest,
                ContractProduct,
            ] {
                assert_eq!(
                    text_of(key, &company(true), &record),
                    None,
                    "{key:?} {blank:?}"
                );
            }
        }
    }

    #[test]
    fn a_blank_trade_name_and_a_blank_broker_name_are_null() {
        let mut with_blank = company(true);
        if let Some(fiscal) = with_blank.fiscal.as_mut() {
            fiscal.trade_name = Some("  ".to_string());
        }
        let record = contract(
            ContractPrint {
                brokerage: Some(Brokerage {
                    broker_id: None,
                    broker_name: Some("\u{200B}".to_string()),
                    commission: Commission::Fixed { cents: 50_000 },
                }),
                ..contract_004()
            },
            joao(),
        );
        assert_eq!(text_of(CompanyTradeName, &with_blank, &record), None);
        assert_eq!(text_of(ContractBroker, &company(true), &record), None);
        assert_eq!(
            text_of(ContractBrokerCommission, &company(true), &record),
            some("R$ 500,00 pelo contrato")
        );
    }

    #[test]
    fn today_its_words_and_the_number_are_frozen_like_any_other_variable() {
        let definition = DocumentDefinition {
            body: vec![paragraph(vec![
                v(DateToday),
                v(DateTodayWords),
                v(DocumentNumber),
            ])],
            ..DocumentDefinition::empty()
        };
        let resolve = |today, number| {
            let record = RecordPrint::None;
            resolve_variables(
                &definition,
                &PrintContext {
                    company: &company(true),
                    record: &record,
                    today,
                    number,
                },
                &covered,
            )
            .unwrap()
        };
        let issued = resolve(day(2027, 1, 1), Some(12));
        assert_eq!(issued[&DateToday].text.as_deref(), Some("01/01/2027"));
        assert_eq!(
            issued[&DateTodayWords].text.as_deref(),
            Some("1º de janeiro de 2027")
        );
        assert_eq!(issued[&DocumentNumber].text.as_deref(), Some("Nº 0012"));
        assert_eq!(issued[&DateToday].group, "Data");
        assert_eq!(issued[&DocumentNumber].group, "Documento");
        assert_eq!(issued[&DocumentNumber].label, "Número do documento");
        let preview = resolve(day(2026, 12, 31), None);
        assert_eq!(preview[&DocumentNumber].text.as_deref(), Some("Nº ____"));
        assert_eq!(
            preview[&DateTodayWords].text.as_deref(),
            Some("31 de dezembro de 2026")
        );
    }

    #[test]
    fn unprintable_registers_are_refused_once_per_variable_on_its_key() {
        let emoji = |value: &str| value.chars().position(|character| character == '😀');
        let definition = DocumentDefinition {
            data_source: DataSource::PurchaseContract,
            partner_role: Some(PartnerRole::Seller),
            body: vec![paragraph(vec![
                v(CompanyName),
                v(PartnerName),
                v(PartnerName),
                v(ContractNotes),
                v(ContractProduct),
            ])],
            ..DocumentDefinition::empty()
        };
        let record = contract(
            ContractPrint {
                notes: Some("linha ok\nlinha 😀".to_string()),
                ..contract_004()
            },
            PartnerPrint {
                name: "😀".to_string(),
                ..joao()
            },
        );
        let named = CompanyPrint {
            name: "Rio 😀".to_string(),
            ..company(true)
        };
        let refused = resolve_variables(
            &definition,
            &PrintContext {
                company: &named,
                record: &record,
                today: day(2026, 12, 21),
                number: None,
            },
            &emoji,
        )
        .unwrap_err();
        let paths: Vec<&str> = refused.iter().map(|detail| detail.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "variables.company.name",
                "variables.partner.name",
                "variables.contract.notes"
            ]
        );
        assert!(
            refused
                .iter()
                .all(|detail| detail.message == UNPRINTABLE_REGISTER)
        );
        assert!(refused.iter().all(|detail| detail.offset.is_none()));
    }

    #[test]
    fn invisible_characters_in_a_register_are_dropped_not_refused() {
        let record = contract(
            contract_004(),
            PartnerPrint {
                name: "Jo\u{200B}ão\u{AD} da\u{FEFF} Silva".to_string(),
                ..joao()
            },
        );
        assert_eq!(
            text_of(PartnerName, &company(true), &record),
            some("João da Silva")
        );
        assert_eq!(clean_registered("a\u{2028}b\u{2029}c"), some("abc"));
        assert_eq!(clean_registered("a\r\n\r\nb"), some("a\n\nb"));
        assert_eq!(clean_registered("a\tb"), some("a b"));
    }

    fn searched(
        record: &RecordPrint,
        definition: &DocumentDefinition,
        free: CheckedFreeValues,
    ) -> String {
        let context = PrintContext {
            company: &company(true),
            record,
            today: day(2026, 12, 21),
            number: None,
        };
        let variables = resolve_variables(definition, &context, &covered).unwrap();
        let values = freeze(definition, &context, variables, &free);
        search_text(record, &values)
    }

    #[test]
    fn the_search_text_of_a_document_without_a_record_holds_only_the_free_texts() {
        let mut definition = DocumentDefinition::empty();
        definition.free_fields = vec![free_field(
            "f_produtox",
            "Produto",
            crate::enterprise::value_objects::document_definition::FreeFieldType::ShortText {
                max_chars: 20,
            },
            false,
        )];
        let mut free = CheckedFreeValues::default();
        free.values.insert(
            FreeFieldId::parse("f_produtox").unwrap(),
            FreeValue::Text("Armazém  Três".to_string()),
        );
        assert_eq!(
            searched(&RecordPrint::None, &definition, free),
            "armazem tres"
        );
        assert_eq!(
            searched(
                &RecordPrint::None,
                &definition,
                CheckedFreeValues::default()
            ),
            ""
        );
    }

    #[test]
    fn the_search_text_never_holds_the_address_ie_phone_or_notes() {
        let mut definition = ac_71(DataSource::PurchaseContract);
        definition.body.push(paragraph(vec![
            v(PartnerStateRegistration),
            v(PartnerPhone),
            v(ContractNotes),
        ]));
        let record = contract(
            ContractPrint {
                notes: Some("observação secreta".to_string()),
                ..contract_004()
            },
            joao(),
        );
        let text = searched(&record, &definition, CheckedFreeValues::default());
        assert!(text.starts_with("joao da silva 52998224725"), "{text}");
        assert!(text.contains(&normalize_for_search("004/2026")), "{text}");
        for private in ["palmeiras", "987654321", "99999", "secreta"] {
            assert!(!text.contains(private), "{private}: {text}");
        }
    }

    #[test]
    fn an_empty_free_field_adds_nothing_to_the_search_text() {
        let mut definition = DocumentDefinition::empty();
        definition.free_fields = vec![
            free_field(
                "f_aaaaaaaa",
                "A",
                crate::enterprise::value_objects::document_definition::FreeFieldType::ShortText {
                    max_chars: 5,
                },
                false,
            ),
            free_field(
                "f_bbbbbbbb",
                "B",
                crate::enterprise::value_objects::document_definition::FreeFieldType::ShortText {
                    max_chars: 5,
                },
                false,
            ),
        ];
        let mut free = CheckedFreeValues::default();
        free.values.insert(
            FreeFieldId::parse("f_bbbbbbbb").unwrap(),
            FreeValue::Text("Soja".to_string()),
        );
        assert_eq!(searched(&RecordPrint::None, &definition, free), "soja");
    }
}

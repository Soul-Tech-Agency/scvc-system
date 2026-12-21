use crate::enterprise::value_objects::document_definition::{Chip, DataSource, DocumentDefinition};
use crate::enterprise::value_objects::variable_key::{VariableGroup, VariableKey};

pub const CONTRACT_READ: &str = "contract:read";
pub const PARTNER_READ: &str = "partner:read";
pub const NO_CONTRACT_PERMISSION: &str = "Você não tem permissão para ver contratos.";
pub const NO_PARTNER_PERMISSION: &str = "Você não tem permissão para ver parceiros.";

fn prints_partner_beyond_name(definition: &DocumentDefinition) -> bool {
    definition.chips().into_iter().any(|(_, chip)| {
        matches!(chip, Chip::Variable(key)
            if key.group() == VariableGroup::Partner && key != VariableKey::PartnerName)
    })
}

pub fn required_permissions(definition: &DocumentDefinition) -> Vec<&'static str> {
    match definition.data_source {
        DataSource::None => Vec::new(),
        DataSource::Partner => vec![PARTNER_READ],
        DataSource::PurchaseContract | DataSource::SaleContract => {
            if prints_partner_beyond_name(definition) {
                vec![CONTRACT_READ, PARTNER_READ]
            } else {
                vec![CONTRACT_READ]
            }
        }
    }
}

pub fn missing_record_permission(
    required: &[&'static str],
    has: impl Fn(&str) -> bool,
) -> Option<(&'static str, &'static str)> {
    if required.contains(&PARTNER_READ) && !has(PARTNER_READ) {
        return Some((PARTNER_READ, NO_PARTNER_PERMISSION));
    }
    if required.contains(&CONTRACT_READ) && !has(CONTRACT_READ) {
        return Some((CONTRACT_READ, NO_CONTRACT_PERMISSION));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::document_definition::{
        Align, BodyBlock, Inline, Marks, PartnerRole, PlainInline, SignatureLine,
    };

    fn with(
        source: DataSource,
        role: Option<PartnerRole>,
        keys: &[VariableKey],
    ) -> DocumentDefinition {
        DocumentDefinition {
            data_source: source,
            partner_role: role,
            body: vec![BodyBlock::Paragraph {
                align: Align::Justify,
                content: keys
                    .iter()
                    .map(|key| Inline::Variable {
                        key: *key,
                        marks: Marks::default(),
                    })
                    .collect(),
            }],
            ..DocumentDefinition::empty()
        }
    }

    #[test]
    fn none_needs_no_record_permission() {
        assert!(
            required_permissions(&with(DataSource::None, None, &[VariableKey::CompanyName]))
                .is_empty()
        );
    }

    #[test]
    fn a_partner_source_needs_partner_read() {
        assert_eq!(
            required_permissions(&with(DataSource::Partner, Some(PartnerRole::Producer), &[])),
            [PARTNER_READ]
        );
    }

    #[test]
    fn a_contract_printing_only_the_partner_name_needs_contract_read() {
        assert_eq!(
            required_permissions(&with(
                DataSource::PurchaseContract,
                Some(PartnerRole::Seller),
                &[VariableKey::PartnerName, VariableKey::ContractTotal]
            )),
            [CONTRACT_READ]
        );
    }

    #[test]
    fn a_contract_printing_the_partner_beyond_the_name_also_needs_partner_read() {
        for key in [
            VariableKey::PartnerDocument,
            VariableKey::PartnerStateRegistration,
            VariableKey::PartnerAddress,
            VariableKey::PartnerCity,
            VariableKey::PartnerState,
            VariableKey::PartnerZip,
            VariableKey::PartnerPhone,
        ] {
            assert_eq!(
                required_permissions(&with(
                    DataSource::SaleContract,
                    Some(PartnerRole::Buyer),
                    &[key]
                )),
                [CONTRACT_READ, PARTNER_READ],
                "{}",
                key.as_str()
            );
        }
    }

    #[test]
    fn a_partner_key_in_a_signature_counts_too() {
        let mut definition = with(DataSource::PurchaseContract, Some(PartnerRole::Seller), &[]);
        definition.signatures = Some(vec![SignatureLine {
            label: vec![PlainInline::Text("VENDEDOR".to_string())],
            caption: vec![PlainInline::Variable(VariableKey::PartnerDocument)],
        }]);
        assert_eq!(
            required_permissions(&definition),
            [CONTRACT_READ, PARTNER_READ]
        );
    }

    #[test]
    fn the_partner_text_wins_whenever_partner_read_is_missing() {
        let required = [CONTRACT_READ, PARTNER_READ];
        assert_eq!(
            missing_record_permission(&required, |_| false),
            Some((PARTNER_READ, NO_PARTNER_PERMISSION))
        );
        assert_eq!(
            missing_record_permission(&required, |permission| permission == PARTNER_READ),
            Some((CONTRACT_READ, NO_CONTRACT_PERMISSION))
        );
        assert_eq!(missing_record_permission(&required, |_| true), None);
        assert_eq!(missing_record_permission(&[], |_| false), None);
    }
}

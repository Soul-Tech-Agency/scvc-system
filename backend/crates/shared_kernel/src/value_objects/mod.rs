macro_rules! text_enum {
    ($name:ident, $field:literal, $message:literal, { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            pub fn as_str(&self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }
        }

        impl std::str::FromStr for $name {
            type Err = $crate::error::DomainError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {
                    $($text => Ok($name::$variant),)+
                    _ => Err($crate::error::DomainError::Invalid {
                        field: $field,
                        message: $message.to_string(),
                    }),
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }
    };
}

#[cfg(test)]
macro_rules! text_enum_tests {
    ($name:ident) => {
        #[test]
        fn every_variant_is_stored_and_serialized_as_the_same_text() {
            for variant in $name::ALL {
                let json = serde_json::to_value(variant).unwrap();
                assert_eq!(
                    json,
                    serde_json::Value::String(variant.as_str().to_string())
                );
            }
        }

        #[test]
        fn every_variant_round_trips_through_its_text() {
            for variant in $name::ALL {
                assert_eq!(variant.as_str().parse::<$name>().unwrap(), *variant);
                assert_eq!(
                    serde_json::from_value::<$name>(serde_json::Value::String(
                        variant.as_str().to_string()
                    ))
                    .unwrap(),
                    *variant
                );
            }
        }

        #[test]
        fn rejects_an_unknown_value() {
            assert!(matches!(
                "unknown".parse::<$name>(),
                Err($crate::error::DomainError::Invalid { .. })
            ));
        }
    };
}

mod address;
mod channel;
mod company_kind;
mod document;
mod email;
mod login_code_purpose;
mod money;
mod movement_kind;
mod partner_type;
pub mod permission;
mod phone;
mod ticket_stock_kind;
mod transfer_purpose;

pub use address::{Address, AddressFields};
pub use channel::Channel;
pub use company_kind::CompanyKind;
pub use document::{Document, DocumentKind};
pub use email::Email;
pub use login_code_purpose::LoginCodePurpose;
pub use money::{MONEY_CAP_CENTS, capped_money};
pub use movement_kind::MovementKind;
pub use partner_type::PartnerType;
pub use permission::{
    IMPLIED_PERMISSIONS, KEY_FORBIDDEN_PERMISSION_PREFIXES, OWNER_GRANTED_PERMISSIONS,
    PAYROLL_READ, PAYROLL_SUMMARY_READ, Permission, effective_codes, effective_permissions,
    key_forbidden_message,
};
pub use phone::Phone;
pub use ticket_stock_kind::TicketStockKind;
pub use transfer_purpose::TransferPurpose;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::DomainError;

    fn texts<T>(all: &[T], as_str: fn(&T) -> &'static str) -> Vec<&'static str> {
        all.iter().map(as_str).collect()
    }

    #[test]
    fn enums_hold_exactly_the_values_the_kernel_doc_lists() {
        assert_eq!(texts(Channel::ALL, Channel::as_str), ["email", "whatsapp"]);
        assert_eq!(
            texts(LoginCodePurpose::ALL, LoginCodePurpose::as_str),
            ["sign_up", "login", "contact_change", "company_purge"]
        );
        assert_eq!(
            texts(TicketStockKind::ALL, TicketStockKind::as_str),
            ["entry", "exit"]
        );
        assert_eq!(
            texts(MovementKind::ALL, MovementKind::as_str),
            [
                "entry",
                "exit",
                "transfer",
                "adjustment",
                "loss",
                "reversal"
            ]
        );
        assert_eq!(
            texts(TransferPurpose::ALL, TransferPurpose::as_str),
            ["purchase", "sale", "correction", "debt_waived"]
        );
        assert_eq!(
            texts(CompanyKind::ALL, CompanyKind::as_str),
            ["farm", "grain_merchant"]
        );
        assert_eq!(
            texts(PartnerType::ALL, PartnerType::as_str),
            [
                "customer",
                "producer",
                "carrier",
                "grain_merchant",
                "driver",
                "broker",
                "employee",
                "supplier"
            ]
        );
    }

    #[test]
    fn whatsapp_does_not_accept_the_snake_case_spelling() {
        assert!("whats_app".parse::<Channel>().is_err());
        assert!(serde_json::from_value::<Channel>(serde_json::json!("whats_app")).is_err());
        assert!(serde_json::from_value::<Channel>(serde_json::json!("WhatsApp")).is_err());
    }

    #[test]
    fn enums_reject_another_case_and_surrounding_spaces() {
        assert!("Farm".parse::<CompanyKind>().is_err());
        assert!("farm ".parse::<CompanyKind>().is_err());
        assert!("GRAIN_MERCHANT".parse::<PartnerType>().is_err());
        assert!("Entry".parse::<MovementKind>().is_err());
        assert!("".parse::<TicketStockKind>().is_err());
    }

    #[test]
    fn an_unknown_value_is_invalid_on_the_enum_field_with_a_pt_br_message() {
        match "unknown".parse::<CompanyKind>() {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "company_kind");
                assert_eq!(message, "Tipo de companhia inválido.");
            }
            other => panic!("expected invalid company_kind, got {other:?}"),
        }
        match "unknown".parse::<PartnerType>() {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "partner_type");
                assert_eq!(message, "Tipo de parceiro inválido.");
            }
            other => panic!("expected invalid partner_type, got {other:?}"),
        }
    }

    #[test]
    fn a_broker_is_stored_serialized_and_displayed_as_broker() {
        assert_eq!(PartnerType::Broker.as_str(), "broker");
        assert_eq!(PartnerType::Broker.to_string(), "broker");
        assert_eq!(
            "broker".parse::<PartnerType>().unwrap(),
            PartnerType::Broker
        );
        assert_eq!(
            serde_json::to_value(PartnerType::Broker).unwrap(),
            serde_json::json!("broker")
        );
        assert_eq!(
            serde_json::from_value::<PartnerType>(serde_json::json!("broker")).unwrap(),
            PartnerType::Broker
        );
    }

    #[test]
    fn a_broker_is_not_accepted_under_its_pt_br_term_or_another_case() {
        for text in ["corretor", "Corretor", "Broker", "BROKER", "broker "] {
            assert!(text.parse::<PartnerType>().is_err(), "{text}");
            assert!(
                serde_json::from_value::<PartnerType>(serde_json::json!(text)).is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn the_types_that_were_stored_before_the_broker_keep_their_texts() {
        let before = [
            (PartnerType::Customer, "customer"),
            (PartnerType::Producer, "producer"),
            (PartnerType::Carrier, "carrier"),
            (PartnerType::GrainMerchant, "grain_merchant"),
            (PartnerType::Driver, "driver"),
        ];

        for (variant, text) in before {
            assert_eq!(variant.as_str(), text);
            assert_eq!(text.parse::<PartnerType>().unwrap(), variant);
        }
        assert_eq!(PartnerType::ALL.len(), before.len() + 3);
    }

    #[test]
    fn an_employee_and_a_supplier_are_stored_serialized_and_displayed_as_their_texts() {
        for (variant, text) in [
            (PartnerType::Employee, "employee"),
            (PartnerType::Supplier, "supplier"),
        ] {
            assert_eq!(variant.as_str(), text);
            assert_eq!(variant.to_string(), text);
            assert_eq!(text.parse::<PartnerType>().unwrap(), variant);
            assert_eq!(
                serde_json::to_value(variant).unwrap(),
                serde_json::json!(text)
            );
            assert_eq!(
                serde_json::from_value::<PartnerType>(serde_json::json!(text)).unwrap(),
                variant
            );
        }
    }

    #[test]
    fn an_employee_and_a_supplier_are_not_accepted_under_their_pt_br_terms_or_another_case() {
        for text in [
            "funcionário",
            "funcionario",
            "Funcionário",
            "Employee",
            "EMPLOYEE",
            "employee ",
            "fornecedor",
            "Fornecedor",
            "Supplier",
            "SUPPLIER",
            " supplier",
        ] {
            assert!(text.parse::<PartnerType>().is_err(), "{text}");
            assert!(
                serde_json::from_value::<PartnerType>(serde_json::json!(text)).is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn the_types_that_were_stored_before_the_employee_and_the_supplier_keep_their_texts() {
        let before = [
            (PartnerType::Customer, "customer"),
            (PartnerType::Producer, "producer"),
            (PartnerType::Carrier, "carrier"),
            (PartnerType::GrainMerchant, "grain_merchant"),
            (PartnerType::Driver, "driver"),
            (PartnerType::Broker, "broker"),
        ];

        for (variant, text) in before {
            assert_eq!(variant.as_str(), text);
            assert_eq!(text.parse::<PartnerType>().unwrap(), variant);
        }
        assert_eq!(PartnerType::ALL.len(), before.len() + 2);
    }

    #[test]
    fn enums_display_as_their_stored_text() {
        assert_eq!(CompanyKind::GrainMerchant.to_string(), "grain_merchant");
        assert_eq!(Channel::WhatsApp.to_string(), "whatsapp");
        assert_eq!(LoginCodePurpose::CompanyPurge.to_string(), "company_purge");
    }
}

macro_rules! text_enum {
    ($name:ident, $field:literal, $message:literal, { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $name {
            #[cfg(test)]
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            pub fn as_str(&self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            pub fn from_text(value: &str) -> Option<Self> {
                match value {
                    $($text => Some($name::$variant),)+
                    _ => None,
                }
            }
        }

        impl std::str::FromStr for $name {
            type Err = shared_kernel::DomainError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                $name::from_text(value).ok_or_else(|| shared_kernel::DomainError::Invalid {
                    field: $field,
                    message: $message.to_string(),
                })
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
        fn every_variant_round_trips_through_its_text() {
            for variant in $name::ALL {
                assert_eq!(variant.as_str().parse::<$name>().unwrap(), *variant);
                assert_eq!(variant.to_string(), variant.as_str());
            }
        }

        #[test]
        fn an_unknown_text_is_invalid() {
            assert!(matches!(
                "unknown".parse::<$name>(),
                Err(shared_kernel::DomainError::Invalid { .. })
            ));
        }
    };
}

pub mod account_kind;
pub mod allocation;
pub mod bill_state;
pub mod billing_basis;
pub mod boleto_line;
pub mod broker_debit;
pub mod broker_leftover;
pub mod calendar;
pub mod card_entry_kind;
pub mod card_kind;
pub mod card_number;
pub mod cash_direction;
pub mod category_kind;
pub mod closing_status;
pub mod commercial_status;
pub mod commission_origin;
pub mod commission_rate;
pub mod commission_status;
pub mod company_withdrawal_status;
pub mod competence;
pub mod competence_plan;
pub mod contract_attachment_kind;
pub mod contract_kind;
pub mod contract_number;
pub mod contract_shortfall;
pub mod doc_type;
pub mod document_media;
pub mod due_day_adjustment;
pub mod employee_payment_kind;
pub mod employee_payment_origin_kind;
pub mod employee_payment_status;
pub mod expense_periods;
pub mod fee_exemption;
pub mod forecast_group;
pub mod freight_method;
pub mod freight_terms;
pub mod harvest_position;
pub mod input_purchase_status;
pub mod installment_status;
pub mod money;
pub mod not_charged_reason;
pub mod offset_purpose;
pub mod offset_reason;
pub mod owner_group;
pub mod paid_days;
pub mod payment_modality;
pub mod payment_terms;
pub mod period;
pub mod period_touch;
pub mod pricing;
pub mod producer_grain;
pub mod producer_note;
pub mod quality_limit;
pub mod removal_reason;
pub mod reopen_reason;
pub mod reversal_cause;
pub mod reversal_reason;
pub mod salary_line;
pub mod service_pricing;
pub mod service_statement_status;
pub mod service_type;
pub mod shareholder_position;
pub mod statement_mode;
pub mod surplus_status;
pub mod system_category;
pub mod text;
pub mod ticket_direction;
pub mod title_kind;
pub mod title_origin;
pub mod transaction_id;
pub mod transaction_origin;
pub mod value_left;
pub mod waiver_shortfall;
pub mod withdrawal_purpose;
pub mod withholding_rate;
pub mod withholding_reason;
pub mod withholding_status;

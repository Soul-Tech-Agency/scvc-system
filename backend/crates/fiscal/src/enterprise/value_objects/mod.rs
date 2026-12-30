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

pub mod access_key;
pub mod cfop;
pub mod commercial_unit;
pub mod correction_status;
pub mod destination;
pub mod file_location;
pub mod fiscal_operation;
pub mod import;
pub mod invoice;
pub mod ncm;
pub mod nfe_environment;
pub mod payment_means;
pub mod rule_taxes;
pub mod sealed_secret;
pub mod state_registration;
pub mod system_tax_profile;
pub mod tax_regime;
pub mod technical_supplier;
pub mod text;
pub mod unit_price;
pub mod vehicle;

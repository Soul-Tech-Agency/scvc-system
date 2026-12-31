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
        }

        impl std::str::FromStr for $name {
            type Err = shared_kernel::DomainError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {
                    $($text => Ok($name::$variant),)+
                    _ => Err(shared_kernel::DomainError::Invalid {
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

pub mod awaiting_alert;
pub mod correction_source;
pub mod deletion_reason;
pub mod direction;
pub mod discount_values;
pub mod do_not_post;
pub mod manual_discount;
pub mod manual_ticket;
pub mod negative_balance;
pub mod normalized_name;
pub mod open_ticket;
pub mod participant_link;
pub mod period;
pub mod plate;
pub mod presence;
pub mod reason;
pub mod residue;
pub mod scale_program;
pub mod scale_review;
pub mod single_discount;
pub mod stock_status;
pub mod text;
pub mod ticket_import;
pub mod ticket_link;
pub mod weight_check;
pub mod weights;

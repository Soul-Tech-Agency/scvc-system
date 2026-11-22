macro_rules! text_enum {
    ($name:ident, $field:literal, $message:literal, { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $name {
            pub fn as_str(&self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }
        }

        impl std::str::FromStr for $name {
            type Err = crate::error::DomainError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(crate::error::DomainError::invalid($field, $message)),
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

mod address;
mod channel;
mod company_kind;
mod document;
mod email;
mod login_code_purpose;
mod movement_kind;
mod partner_type;
mod permission;
mod phone;
mod ticket_stock_kind;
mod transfer_purpose;

pub use address::{Address, AddressFields};
pub use channel::Channel;
pub use company_kind::CompanyKind;
pub use document::{Document, DocumentKind};
pub use email::Email;
pub use login_code_purpose::LoginCodePurpose;
pub use movement_kind::MovementKind;
pub use partner_type::PartnerType;
pub use permission::{Permission, PermissionKinds};
pub use phone::Phone;
pub use ticket_stock_kind::TicketStockKind;
pub use transfer_purpose::TransferPurpose;

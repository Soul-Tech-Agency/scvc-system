mod company;
mod member;
mod partner;
mod user;

pub use company::{CompanySummary, find_companies};
pub use member::{MemberContact, Membership, find_member_contacts, find_membership};
pub use partner::{PartnerDetails, PartnerSummary, find_partner_details, find_partners};
pub(crate) use partner::{AddressRow, parse_types};
pub use user::{Contact, UserContact, UserSummary, find_user_by_contact, find_user_contacts};

use shared_kernel::{DomainError, RepositoryError};

pub(crate) fn repository_error(error: sqlx::Error) -> RepositoryError {
    match &error {
        sqlx::Error::Database(database) if database.is_unique_violation() => {
            RepositoryError::Conflict(database.constraint().unwrap_or_default().to_string())
        }
        _ => RepositoryError::Unexpected(Box::new(error)),
    }
}

pub(crate) fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

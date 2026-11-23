mod company;
mod member;
mod partner;
mod user;

pub use company::{CompanySummary, find_companies};
pub use member::{
    MemberContact, Membership, find_member_contacts, find_member_names, find_membership,
};
pub(crate) use member::{NamedMembership, find_named_membership};
pub(crate) use partner::{AddressRow, parse_types};
pub use partner::{
    PartnerDetails, PartnerSummary, find_partner_details, find_partner_ids_including_removed,
    find_partners,
};
pub use user::{Contact, UserContact, UserSummary, find_user_by_contact, find_user_contacts};

use shared_kernel::{DomainError, RepositoryError};

pub(crate) fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

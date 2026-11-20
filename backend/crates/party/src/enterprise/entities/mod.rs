pub(crate) mod company;
pub(crate) mod member;
pub(crate) mod partner;
pub(crate) mod user;

pub(crate) use company::Company;
pub(crate) use member::Member;
pub(crate) use partner::{Partner, PartnerFields};
pub(crate) use user::User;

use shared_kernel::DomainError;

fn required_name(value: &str) -> Result<String, DomainError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(DomainError::invalid("name", "Informe o nome."));
    }
    Ok(trimmed.to_string())
}

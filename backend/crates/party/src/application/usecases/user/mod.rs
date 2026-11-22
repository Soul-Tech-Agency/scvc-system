pub(crate) mod cancel_purge;
pub(crate) mod confirm;
pub(crate) mod confirm_purge;
pub(crate) mod get;
pub(crate) mod purge;
pub(crate) mod purge_unconfirmed;
pub(crate) mod register;
pub(crate) mod remove;
pub(crate) mod request_purge;
pub(crate) mod start_scheduled_purges;
pub(crate) mod update;
pub(crate) mod verify_contact;

use serde_json::{Value, json};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::{Company, User, UserPurgeRequest};

pub(crate) const PERSONAL_FIELDS: [&str; 4] = ["/name", "/email", "/phone", "/document"];

pub(crate) fn snapshot(user: &User) -> Value {
    json!({
        "id": user.id(),
        "name": user.name(),
        "email": user.email().as_str(),
        "phone": user.phone().as_str(),
        "document": user.document().as_str(),
        "confirmed_at": user.confirmed_at(),
        "created_at": user.created_at(),
        "deleted_at": user.deleted_at(),
    })
}

pub(crate) fn purge_request_snapshot(request: &UserPurgeRequest) -> Value {
    json!({
        "id": request.id(),
        "user_id": request.user_id(),
        "channel": request.channel().as_str(),
        "status": request.status().as_str(),
        "purge_at": request.purge_at(),
        "created_at": request.created_at(),
    })
}

fn ensure_not_sole_owner(user_id: Uuid, companies: &[Company]) -> Result<(), DomainError> {
    let mut names: Vec<&str> = companies
        .iter()
        .filter(|company| company.is_sole_owner(user_id))
        .map(Company::name)
        .collect();
    if names.is_empty() {
        return Ok(());
    }
    names.sort_unstable();
    let message = match names.as_slice() {
        [name] => format!(
            "Você é o único dono da empresa {name}. Defina outro dono antes de excluir sua conta."
        ),
        [rest @ .., last] => format!(
            "Você é o único dono das empresas {} e {last}. Defina outro dono antes de excluir sua conta.",
            rest.join(", ")
        ),
        [] => String::new(),
    };
    Err(DomainError::rule("sole_owner", message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::company::tests::company;

    fn named(name: &str, owner: Uuid) -> Company {
        let mut company = company(owner);
        company.rename(name).unwrap();
        company
    }

    #[test]
    fn sole_owner_message_names_one_company() {
        let user_id = Uuid::now_v7();

        let error = ensure_not_sole_owner(user_id, &[named("Fazenda A", user_id)]).unwrap_err();

        assert_eq!(
            error.to_string(),
            "Você é o único dono da empresa Fazenda A. Defina outro dono antes de excluir sua conta."
        );
    }

    #[test]
    fn sole_owner_message_lists_every_company() {
        let user_id = Uuid::now_v7();
        let companies = [
            named("Cerealista C", user_id),
            named("Fazenda A", user_id),
            named("Fazenda B", user_id),
        ];

        let error = ensure_not_sole_owner(user_id, &companies).unwrap_err();

        assert_eq!(
            error.to_string(),
            "Você é o único dono das empresas Cerealista C, Fazenda A e Fazenda B. Defina outro dono antes de excluir sua conta."
        );
    }
}

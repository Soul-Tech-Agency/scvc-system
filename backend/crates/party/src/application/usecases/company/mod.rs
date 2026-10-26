pub mod cancel_purge;
pub mod confirm_purge;
pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod request_purge;
pub mod start_scheduled_purges;
pub mod update;
pub mod update_assistant;

use std::collections::BTreeSet;

use serde_json::json;
use shared_kernel::{Actor, Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::company_purge_request::CompanyPurgeRequest;

const PERSONAL_FIELDS: [&str; 1] = ["/document"];

fn purge_request_json(request: &CompanyPurgeRequest) -> serde_json::Value {
    json!({
        "id": request.id(),
        "company_id": request.company_id(),
        "requested_by": request.requested_by(),
        "channel": request.channel().as_str(),
        "status": request.status().as_str(),
        "purge_at": request.purge_at(),
        "canceled_by": request.canceled_by(),
        "created_at": request.created_at(),
    })
}

fn purge_request_subjects(request: &CompanyPurgeRequest) -> Vec<Uuid> {
    let mut subjects = vec![request.requested_by()];
    if let Some(canceled_by) = request.canceled_by()
        && canceled_by != request.requested_by()
    {
        subjects.push(canceled_by);
    }
    subjects
}

async fn removed_company_owned_by(
    company_repository: &dyn CompanyRepository,
    caller: &Caller,
    company_id: Uuid,
) -> Result<(Actor, Company), UseCaseError> {
    let user_id = caller.require_user()?;
    let company = company_repository
        .find_any(company_id)
        .await?
        .filter(|company| company.deleted_at().is_some())
        .ok_or(UseCaseError::NotFound("company"))?;
    let member = company
        .active_member_of(user_id)
        .ok_or(UseCaseError::NotFound("company"))?;
    if !member.is_owner() {
        return Err(UseCaseError::Forbidden("owner"));
    }

    let actor = Actor::user(
        caller.request_id(),
        user_id,
        company.id(),
        true,
        BTreeSet::new(),
    );
    Ok((actor, company))
}

fn company_json(company: &Company) -> serde_json::Value {
    json!({
        "id": company.id(),
        "name": company.name(),
        "document": company.document().as_str(),
        "kind": company.kind().as_str(),
        "created_at": company.created_at(),
        "deleted_at": company.deleted_at(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::company_owned_by;

    #[test]
    fn every_personal_field_points_to_a_value_of_the_audited_company() {
        let json = company_json(&company_owned_by(uuid::Uuid::now_v7()));

        for pointer in PERSONAL_FIELDS {
            assert!(
                json.pointer(pointer).is_some_and(|value| value.is_string()),
                "{pointer}"
            );
        }
    }

    #[test]
    fn whoever_asked_and_canceled_their_own_request_is_one_subject() {
        let owner_id = uuid::Uuid::now_v7();
        let mut company = company_owned_by(owner_id);
        company
            .request_purge(owner_id, shared_kernel::value_objects::Channel::Email)
            .unwrap();
        company.cancel_purge(owner_id).unwrap();

        assert_eq!(
            purge_request_subjects(company.purge_request().unwrap()),
            [owner_id]
        );
    }

    #[test]
    fn the_audited_purge_request_keeps_its_values_as_stored() {
        let owner_id = uuid::Uuid::now_v7();
        let mut company = company_owned_by(owner_id);
        let request = company
            .request_purge(owner_id, shared_kernel::value_objects::Channel::WhatsApp)
            .unwrap()
            .clone();

        let json = purge_request_json(&request);

        assert_eq!(json["channel"], "whatsapp");
        assert_eq!(json["status"], "awaiting_code");
        assert_eq!(json["requested_by"], serde_json::json!(owner_id));
        assert!(json["purge_at"].is_null());
        assert!(json["canceled_by"].is_null());
    }

    #[test]
    fn the_audited_company_keeps_its_kind_as_stored() {
        let json = company_json(&company_owned_by(uuid::Uuid::now_v7()));

        assert_eq!(json["kind"], "grain_merchant");
        assert_eq!(json["document"], "11222333000181");
        assert!(json["deleted_at"].is_null());
    }
}

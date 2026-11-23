pub(crate) mod get;
pub(crate) mod get_own;
pub(crate) mod list;
pub(crate) mod purge;
pub(crate) mod remove;
pub(crate) mod update;

use serde_json::{Value, json};
use shared_kernel::Actor;

use crate::application::repositories::MemberDetails;
use crate::enterprise::entities::Member;

pub(crate) fn snapshot(member: &Member) -> Value {
    json!({
        "id": member.id(),
        "user_id": member.user_id(),
        "role": member.role().as_str(),
        "permissions": member.permissions().iter().map(|p| p.as_str()).collect::<Vec<_>>(),
        "created_at": member.created_at(),
        "deleted_at": member.deleted_at(),
    })
}

fn visible_to(actor: &Actor, mut details: MemberDetails) -> MemberDetails {
    let allowed =
        actor.has("member_contact:read") || actor.user_id() == Some(details.member.user_id());
    if !allowed {
        details.phone = None;
    }
    details
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use uuid::Uuid;

    use crate::application::repositories::fakes::FakeParty;
    use crate::enterprise::entities::Company;
    use crate::enterprise::entities::company::tests::{company, with_member};
    use crate::enterprise::entities::user::tests::{user, user_with};
    use crate::enterprise::value_objects::Role;

    pub(crate) struct Setup {
        pub(crate) fake: Arc<FakeParty>,
        pub(crate) company: Company,
        pub(crate) owner_user_id: Uuid,
        pub(crate) owner_member_id: Uuid,
        pub(crate) user_id: Uuid,
        pub(crate) member_id: Uuid,
    }

    pub(crate) fn setup(role: Role) -> Setup {
        let fake = FakeParty::new();
        let owner_user = user();
        let member_user = user_with("bia@example.com", "+5514988887777", "11222333000181");
        let company = with_member(company(owner_user.id()), member_user.id(), role);
        let id_of = |user_id: Uuid| {
            company
                .members()
                .iter()
                .find(|m| m.user_id() == user_id)
                .map(|m| m.id())
                .unwrap()
        };
        let owner_member_id = id_of(owner_user.id());
        let member_id = id_of(member_user.id());
        fake.add_user(owner_user.clone());
        fake.add_user(member_user.clone());
        fake.add_company(company.clone());
        Setup {
            fake,
            company,
            owner_user_id: owner_user.id(),
            owner_member_id,
            user_id: member_user.id(),
            member_id,
        }
    }

    impl Setup {
        pub(crate) fn stored(&self) -> Company {
            self.fake.company(self.company.id()).unwrap()
        }
    }
}

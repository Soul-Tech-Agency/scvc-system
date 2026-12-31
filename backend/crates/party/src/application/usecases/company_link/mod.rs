pub mod list;
pub mod register;
pub mod remove;

use serde_json::json;
use shared_kernel::Actor;
use shared_kernel::events::ActionPerformed;

use crate::enterprise::entities::company_link::CompanyLink;

fn link_json(link: &CompanyLink) -> serde_json::Value {
    json!({
        "id": link.id(),
        "farm_company_id": link.farm_company_id(),
        "grain_merchant_company_id": link.grain_merchant_company_id(),
        "partner_id": link.partner_id(),
        "created_by": link.created_by(),
        "created_at": link.created_at(),
    })
}

pub fn shows_partner(actor: &Actor, link: &CompanyLink) -> bool {
    actor.company_id() == link.grain_merchant_company_id() && actor.has("partner:read")
}

fn audit_both_sides(
    actor: &Actor,
    action: ActionPerformed,
    link: &CompanyLink,
) -> Vec<ActionPerformed> {
    let mut merchant = action.clone();
    merchant.company_id = Some(link.grain_merchant_company_id());
    merchant.subject_ids = vec![link.partner_id()];
    let mut farm = action;
    farm.company_id = Some(link.farm_company_id());
    farm.subject_ids = Vec::new();
    for state in [&mut farm.before, &mut farm.after].into_iter().flatten() {
        if let Some(fields) = state.as_object_mut() {
            fields.remove("partner_id");
        }
    }
    if actor.company_id() == link.farm_company_id() {
        vec![farm, merchant]
    } else {
        vec![merchant, farm]
    }
}

#[cfg(test)]
struct Sides {
    farm: crate::enterprise::entities::company::Company,
    merchant: crate::enterprise::entities::company::Company,
    user_id: uuid::Uuid,
}

#[cfg(test)]
fn sides() -> Sides {
    use shared_kernel::value_objects::{CompanyKind, Document};

    use crate::enterprise::entities::company::Company;

    let user_id = uuid::Uuid::now_v7();
    let farm = Company::new(
        "Fazenda Boa Vista",
        Document::new("52998224725").unwrap(),
        CompanyKind::Farm,
        user_id,
    )
    .unwrap();
    let merchant = Company::new(
        "Cerealista Central",
        Document::new("11222333000181").unwrap(),
        CompanyKind::GrainMerchant,
        user_id,
    )
    .unwrap();
    Sides {
        farm,
        merchant,
        user_id,
    }
}

#[cfg(test)]
fn view(
    sides: &Sides,
) -> crate::application::repositories::traits::company_link_repository::CompanyLinkView {
    let record = crate::application::usecases::fixtures::partner(
        sides.merchant.id(),
        "Fazenda Boa Vista",
        "52998224725",
    );
    crate::application::repositories::traits::company_link_repository::CompanyLinkView {
        link: CompanyLink::new(&sides.farm, &sides.merchant, &record, &[], sides.user_id).unwrap(),
        farm_name: sides.farm.name().to_string(),
        grain_merchant_name: sides.merchant.name().to_string(),
        partner_name: record.name().to_string(),
        partner_removed: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{owner_of, restricted_in};

    #[test]
    fn audits_on_both_sides_with_the_partner_only_on_the_grain_merchants_record() {
        let sides = sides();
        let link = view(&sides).link;
        let actor = owner_of(&sides.merchant, sides.user_id);
        let action = ActionPerformed::new(
            &actor,
            "party.company_link.create",
            "company_link",
            link.id(),
        )
        .after(link_json(&link));

        let actions = audit_both_sides(&actor, action, &link);

        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].company_id, Some(sides.merchant.id()));
        assert_eq!(actions[0].subject_ids, [link.partner_id()]);
        assert_eq!(actions[1].company_id, Some(sides.farm.id()));
        assert!(actions[1].subject_ids.is_empty());
        assert_eq!(actions[1].action, "party.company_link.create");
        assert_eq!(
            actions[0].after.as_ref().unwrap()["partner_id"],
            json!(link.partner_id())
        );
        let farm_after = actions[1].after.as_ref().unwrap();
        assert!(farm_after.get("partner_id").is_none());
        assert_eq!(farm_after["id"], json!(link.id()));
    }

    #[test]
    fn the_farms_audit_copy_of_a_removal_has_no_partner() {
        let sides = sides();
        let link = view(&sides).link;
        let actor = owner_of(&sides.farm, sides.user_id);
        let action = ActionPerformed::new(
            &actor,
            "party.company_link.remove",
            "company_link",
            link.id(),
        )
        .before(link_json(&link));

        let actions = audit_both_sides(&actor, action, &link);

        assert_eq!(actions[0].company_id, Some(sides.farm.id()));
        assert!(
            actions[0]
                .before
                .as_ref()
                .unwrap()
                .get("partner_id")
                .is_none()
        );
        assert!(
            actions[1]
                .before
                .as_ref()
                .unwrap()
                .get("partner_id")
                .is_some()
        );
    }

    #[test]
    fn the_partner_shows_only_on_the_grain_merchants_side_with_partner_read() {
        let sides = sides();
        let link = view(&sides).link;

        assert!(shows_partner(
            &owner_of(&sides.merchant, sides.user_id),
            &link
        ));
        assert!(shows_partner(
            &restricted_in(&sides.merchant, sides.user_id, &["partner:read"]),
            &link
        ));
        assert!(!shows_partner(
            &restricted_in(&sides.merchant, sides.user_id, &[]),
            &link
        ));
        assert!(!shows_partner(&owner_of(&sides.farm, sides.user_id), &link));
        assert!(!shows_partner(
            &restricted_in(&sides.farm, sides.user_id, &["partner:read"]),
            &link
        ));
    }
}

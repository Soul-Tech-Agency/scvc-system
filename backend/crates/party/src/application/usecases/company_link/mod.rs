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
        link: CompanyLink::new(&sides.farm, &sides.merchant, &record, sides.user_id).unwrap(),
        farm_name: sides.farm.name().to_string(),
        grain_merchant_name: sides.merchant.name().to_string(),
        partner_name: record.name().to_string(),
        partner_removed: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::owner_of;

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
        );

        let actions = audit_both_sides(&actor, action, &link);

        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].company_id, Some(sides.merchant.id()));
        assert_eq!(actions[0].subject_ids, [link.partner_id()]);
        assert_eq!(actions[1].company_id, Some(sides.farm.id()));
        assert!(actions[1].subject_ids.is_empty());
        assert_eq!(actions[1].action, "party.company_link.create");
    }
}

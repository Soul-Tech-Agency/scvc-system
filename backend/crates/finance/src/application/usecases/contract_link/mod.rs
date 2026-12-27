pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use std::collections::HashMap;

use serde_json::json;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::usecases::contract::figures::{ContractView, views};
use crate::application::usecases::{LabelIds, Repositories, rule};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_link::ContractLink;

pub const NOT_LINKABLE: &str =
    "Só é possível ligar contratos abertos do mesmo produto e da mesma safra.";
pub const EXCEEDS: &str = "A quantidade ligada passa do que o contrato ainda tem livre.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractLinkView {
    pub link: ContractLink,
    pub sale: ContractView,
    pub purchase: ContractView,
}

pub fn link_json(link: &ContractLink) -> serde_json::Value {
    json!({
        "id": link.id(),
        "company_id": link.company_id(),
        "sale_contract_id": link.sale_contract_id(),
        "purchase_contract_id": link.purchase_contract_id(),
        "quantity": link.quantity(),
        "created_at": link.created_at(),
    })
}

pub fn partner_ids<'a>(contracts: impl IntoIterator<Item = &'a Contract>) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = contracts.into_iter().map(Contract::partner_id).collect();
    ids.sort();
    ids.dedup();
    ids
}

pub fn label_ids(links: &[ContractLinkView]) -> LabelIds {
    let mut ids = LabelIds::default();
    for view in links {
        for contract in [&view.sale.contract, &view.purchase.contract] {
            ids.partners.push(contract.partner_id());
            ids.products.push(contract.product_id());
            ids.harvests.push(contract.harvest_id());
        }
    }
    ids
}

pub async fn link_views(
    repositories: &Repositories,
    company_id: Uuid,
    links: Vec<ContractLink>,
) -> Result<Vec<ContractLinkView>, UseCaseError> {
    let mut ids: Vec<Uuid> = links
        .iter()
        .flat_map(|link| [link.sale_contract_id(), link.purchase_contract_id()])
        .collect();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let contracts = repositories.contracts.find_many(company_id, &ids).await?;
    let views: HashMap<Uuid, ContractView> = views(repositories, company_id, contracts)
        .await?
        .into_iter()
        .map(|view| (view.contract.id(), view))
        .collect();
    Ok(links
        .into_iter()
        .filter_map(|link| {
            Some(ContractLinkView {
                sale: views.get(&link.sale_contract_id())?.clone(),
                purchase: views.get(&link.purchase_contract_id())?.clone(),
                link,
            })
        })
        .collect())
}

pub fn check_linkable(sale: &Contract, purchase: &Contract) -> Result<(), UseCaseError> {
    use crate::enterprise::value_objects::contract_kind::ContractKind;

    if sale.kind() != ContractKind::Sale
        || purchase.kind() != ContractKind::Purchase
        || !sale.is_open()
        || !purchase.is_open()
        || sale.product_id() != purchase.product_id()
        || sale.harvest_id() != purchase.harvest_id()
        || sale.agreed_value().is_some()
        || purchase.agreed_value().is_some()
    {
        return Err(rule("contracts_not_linkable", NOT_LINKABLE));
    }
    Ok(())
}

pub async fn check_room(
    repositories: &Repositories,
    company_id: Uuid,
    contracts: [&Contract; 2],
    added: i64,
) -> Result<(), UseCaseError> {
    let ids = [contracts[0].id(), contracts[1].id()];
    let totals = repositories.contracts.totals(company_id, &ids).await?;
    for contract in contracts {
        let covered = totals
            .get(&contract.id())
            .map_or(0, |totals| totals.covered);
        if i128::from(covered) + i128::from(added) > i128::from(contract.quantity().unwrap_or(0)) {
            return Err(rule("link_exceeds_contract", EXCEEDS));
        }
    }
    Ok(())
}

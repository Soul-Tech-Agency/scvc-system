pub mod get;
pub mod list;

use std::collections::HashMap;

use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::usecases::{LabelIds, Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::commission::{Commission, paid_shares, settled_of_live};
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommissionView {
    pub commission: Commission,
    pub brokerage: Brokerage,
    /// What is still to pay of it; `None` when it doesn't count in a payable.
    pub open: Option<i64>,
}

pub async fn views(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    commissions: Vec<Commission>,
) -> Result<(Vec<CommissionView>, Labels), UseCaseError> {
    let mut ids: Vec<Uuid> = commissions.iter().map(Commission::brokerage_id).collect();
    ids.sort();
    ids.dedup();
    let brokerages = if ids.is_empty() {
        Vec::new()
    } else {
        repositories.brokerages.find_many(company_id, &ids).await?
    };
    let mut label_ids = LabelIds {
        allocation_sales: commissions
            .iter()
            .filter_map(|commission| match commission.origin() {
                CommissionOrigin::SaleAllocation(id) => Some(id),
                _ => None,
            })
            .collect(),
        ..LabelIds::default()
    };
    for brokerage in &brokerages {
        label_ids.partners.push(brokerage.broker_id());
        label_ids.contracts.push(brokerage.contract_id());
        label_ids
            .titles
            .push(TitleOrigin::Brokerage(brokerage.id()));
    }
    let labels = load_labels(repositories, ports, company_id, label_ids).await?;
    let (all, marks) = if ids.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        (
            repositories
                .commissions
                .of_brokerages(company_id, &ids)
                .await?,
            repositories
                .commissions
                .paid_marks(company_id, &ids)
                .await?,
        )
    };
    let settled: HashMap<Uuid, i64> = ids
        .iter()
        .filter_map(|id| {
            let of_bill = all
                .iter()
                .filter(|commission| commission.brokerage_id() == *id);
            Some((*id, settled_of_live(labels.title_of(*id)?, of_bill)))
        })
        .collect();
    let paid = paid_shares(&all, &settled, &marks);
    let views = commissions
        .into_iter()
        .filter_map(|commission| {
            let brokerage = brokerages
                .iter()
                .find(|brokerage| brokerage.id() == commission.brokerage_id())?
                .clone();
            let open = commission
                .status()
                .counts()
                .then(|| commission.counted() - paid.get(&commission.id()).copied().unwrap_or(0));
            Some(CommissionView {
                commission,
                brokerage,
                open,
            })
        })
        .collect();
    Ok((views, labels))
}

#[cfg(test)]
pub(crate) mod scenario {
    use uuid::Uuid;

    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
    use crate::enterprise::entities::brokerage::Brokerage;
    use crate::enterprise::entities::contract::Contract;
    use crate::enterprise::value_objects::commission_rate::CommissionRate;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    pub struct Scenario {
        pub dated: Brokerage,
        pub undated: Brokerage,
        pub contract: Contract,
        pub other_contract: Contract,
        pub deliveries: Vec<Uuid>,
    }

    async fn deliver(kit: &Kit, contract: &Contract, occurred_at: &str) -> Uuid {
        let sale = kit.sale(kit.buyer, 500, occurred_at);
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: sale.id(),
                    buyer_id: None,
                    price_per_sack: None,
                    contract_id: Some(contract.id()),
                    due_on: None,
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: None,
                },
            )
            .await
            .unwrap()
            .data
            .whole_allocation_id()
            .unwrap()
    }

    pub async fn build(kit: &Kit) -> Scenario {
        let contract = kit.numbered(
            kit.contract(
                ContractKind::Sale,
                2_000,
                Pricing::Fixed(13_000),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
            "004/2026",
        );
        let other_contract = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::Fixed(13_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let dated = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
        let undated = kit.brokerage(&other_contract, CommissionRate::PerSack(10), None);
        let deliveries = vec![
            deliver(kit, &contract, "2026-03-10T15:00:00Z").await,
            deliver(kit, &contract, "2026-03-11T15:00:00Z").await,
            deliver(kit, &other_contract, "2026-04-02T15:00:00Z").await,
        ];
        kit.pay(&kit.broker_payable(dated.id()).unwrap(), 6_000);
        Scenario {
            dated,
            undated,
            contract,
            other_contract,
            deliveries,
        }
    }
}

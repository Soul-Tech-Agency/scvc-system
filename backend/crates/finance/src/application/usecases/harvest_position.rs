use std::collections::{BTreeMap, HashMap};

use shared_kernel::{Actor, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::harvest_catalog::HarvestInfo;
use crate::application::repositories::traits::contract_repository::ContractFilter;
use crate::application::repositories::traits::partner_contract_repository::PartnerContractFilter;
use crate::application::repositories::traits::purchase_repository::PurchaseFilter;
use crate::application::repositories::traits::sale_repository::SaleFilter;
use crate::application::usecases::{Ports, Repositories, invalid};
use crate::enterprise::entities::harvest_closing::HarvestClosing;
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::harvest_position::{HarvestPosition, checked_sum};
use crate::enterprise::value_objects::owner_group::OwnerGroup;

const PER_PAGE: u32 = 100;

pub struct HarvestPositionRequest {
    pub harvest_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerBalance {
    pub owner_id: Option<Uuid>,
    pub owner_name: Option<String>,
    pub quantity: i64,
    pub group: OwnerGroup,
}

pub fn counts_in_group_total(owner_id: Option<Uuid>, quantity: i64) -> bool {
    quantity > 0 || owner_id.is_none()
}

pub fn counts_as_owing(owner_id: Option<Uuid>, quantity: i64) -> bool {
    quantity < 0 && owner_id.is_some()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerBalances {
    pub owners: Vec<OwnerBalance>,
    pub house_total: i64,
    pub third_party_total: i64,
    /// Sum of the partners' negative balances (zero or less): grain that left beyond a producer's balance.
    pub owing_total: i64,
    /// Net: `house_total + third_party_total + owing_total`.
    pub silo_total: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductPosition {
    pub product_id: Uuid,
    pub product_name: Option<String>,
    pub position: HarvestPosition,
    pub balances: Option<OwnerBalances>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerContractLine {
    pub id: Uuid,
    pub number: String,
    pub open: bool,
    pub seller_id: Uuid,
    pub seller_name: Option<String>,
    pub buyer_id: Uuid,
    pub buyer_name: Option<String>,
    pub quantity: i64,
    pub delivered: i64,
    pub to_deliver: i64,
    pub price_per_sack: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerContractsOfProduct {
    pub product_id: Uuid,
    pub product_name: Option<String>,
    pub contracts: Vec<PartnerContractLine>,
    pub quantity: i64,
    pub delivered: i64,
    /// Sums the open contracts only, as the company's figure does.
    pub to_deliver: i64,
}

pub struct HarvestPositionResponse {
    /// `None` unless the caller is the owner or has `partner_contract:read`, and is no assistant
    /// connection (ADR 0019, Decision 5 and D2-1).
    pub partner_contracts: Option<Vec<PartnerContractsOfProduct>>,
    pub harvest_id: Uuid,
    pub harvest_name: String,
    pub closing: Option<HarvestClosing>,
    pub products: Vec<ProductPosition>,
    pub bought: i64,
    pub sold: i64,
    pub owing_total: Option<i64>,
    pub silo_total: Option<i64>,
}

pub struct HarvestPositionUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn counts(status: CommercialStatus) -> bool {
    !matches!(
        status,
        CommercialStatus::Canceled | CommercialStatus::Reverted
    )
}

impl HarvestPositionUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: HarvestPositionRequest,
    ) -> Result<HarvestPositionResponse, UseCaseError> {
        actor.require("finance_report:read")?;
        let harvest_id = request
            .harvest_id
            .ok_or_else(|| invalid("harvest_id", "Informe a safra."))?;
        let company_id = actor.company_id();
        let harvest = self
            .ports
            .harvests
            .find(company_id, &[harvest_id])
            .await?
            .into_iter()
            .find(|harvest| harvest.id == harvest_id)
            .ok_or(UseCaseError::NotFound("harvest"))?;
        let mut response = compute(
            &self.repositories,
            &self.ports,
            company_id,
            harvest,
            actor.has("stock_balance:read"),
        )
        .await?;
        if sees_partner_contracts(actor) {
            response.partner_contracts = Some(
                partner_contracts(&self.repositories, &self.ports, company_id, harvest_id).await?,
            );
        }
        response.closing = self
            .repositories
            .harvest_closings
            .in_force(company_id, harvest_id)
            .await?;
        Ok(response)
    }
}

fn sees_partner_contracts(actor: &Actor) -> bool {
    actor.caller().assistant_connection_id().is_none() && actor.has("partner_contract:read")
}

/// The harvest's partner contracts, never mixed into the company figures above: they come from
/// their own table and add to no total of the position.
async fn partner_contracts(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    harvest_id: Uuid,
) -> Result<Vec<PartnerContractsOfProduct>, UseCaseError> {
    let contracts = repositories
        .partner_contracts
        .find_all(
            company_id,
            &PartnerContractFilter {
                harvest_id: Some(harvest_id),
                ..PartnerContractFilter::default()
            },
        )
        .await?;
    if contracts.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = contracts.iter().map(|contract| contract.id()).collect();
    let delivered = repositories
        .partner_contracts
        .delivered(company_id, &ids)
        .await?;
    let mut partner_ids: Vec<Uuid> = contracts
        .iter()
        .flat_map(|contract| [contract.seller_id(), contract.buyer_id()])
        .collect();
    partner_ids.sort();
    partner_ids.dedup();
    let names = ports.partners.names(company_id, &partner_ids).await?;
    let mut product_ids: Vec<Uuid> = contracts
        .iter()
        .map(|contract| contract.product_id())
        .collect();
    product_ids.sort();
    product_ids.dedup();
    let products = ports.products.find(company_id, &product_ids).await?;

    let mut grouped: BTreeMap<Uuid, Vec<PartnerContractLine>> = BTreeMap::new();
    for contract in &contracts {
        let delivered = delivered.get(&contract.id()).copied().unwrap_or(0);
        grouped
            .entry(contract.product_id())
            .or_default()
            .push(PartnerContractLine {
                id: contract.id(),
                number: contract.number().as_str().to_string(),
                open: contract.is_open(),
                seller_id: contract.seller_id(),
                seller_name: names.get(&contract.seller_id()).cloned(),
                buyer_id: contract.buyer_id(),
                buyer_name: names.get(&contract.buyer_id()).cloned(),
                quantity: contract.quantity(),
                delivered,
                to_deliver: (contract.quantity() - delivered).max(0),
                price_per_sack: contract.price_per_sack(),
            });
    }
    let mut lines = Vec::new();
    for (product_id, mut contracts) in grouped {
        contracts.sort_by(|a, b| a.number.cmp(&b.number).then(a.id.cmp(&b.id)));
        lines.push(PartnerContractsOfProduct {
            product_id,
            product_name: products
                .iter()
                .find(|product| product.id == product_id)
                .map(|product| product.name.clone()),
            quantity: checked_sum(contracts.iter().map(|line| line.quantity))?,
            delivered: checked_sum(contracts.iter().map(|line| line.delivered))?,
            to_deliver: checked_sum(
                contracts
                    .iter()
                    .filter(|line| line.open)
                    .map(|line| line.to_deliver),
            )?,
            contracts,
        });
    }
    lines.sort_by(|a, b| {
        (
            a.product_name.is_none(),
            a.product_name.as_deref().map(str::to_lowercase),
            a.product_id,
        )
            .cmp(&(
                b.product_name.is_none(),
                b.product_name.as_deref().map(str::to_lowercase),
                b.product_id,
            ))
    });
    Ok(lines)
}

pub async fn compute(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    harvest: HarvestInfo,
    shows_owners: bool,
) -> Result<HarvestPositionResponse, UseCaseError> {
    let harvest_id = harvest.id;
    let mut positions: BTreeMap<Uuid, HarvestPosition> = BTreeMap::new();
    for purchase in purchases(repositories, company_id, harvest_id).await? {
        if counts(purchase.status()) {
            let item = purchase.item();
            positions
                .entry(purchase.product_id())
                .or_default()
                .bought
                .add(item.quantity(), item.value())?;
        }
    }
    for sale in sales(repositories, company_id, harvest_id).await? {
        if counts(sale.status()) {
            let position = positions.entry(sale.product_id()).or_default();
            for item in sale.items() {
                position.sold.add(item.quantity(), item.value())?;
            }
        }
    }
    let groups = repositories
        .contracts
        .aggregate(
            company_id,
            &ContractFilter {
                harvest_id: Some(harvest_id),
                ..ContractFilter::default()
            },
        )
        .await?;
    for group in groups.iter().filter(|group| group.open) {
        let position = positions.entry(group.product_id).or_default();
        match group.kind {
            ContractKind::Sale => {
                position.to_deliver = checked_sum([position.to_deliver, group.to_move.quantity])?
            }
            ContractKind::Purchase => {
                position.to_receive = checked_sum([position.to_receive, group.to_move.quantity])?
            }
        }
    }

    let balances = ports
        .stock
        .grain_balances(company_id, Some(harvest_id))
        .await?;
    let mut per_product: HashMap<Uuid, Vec<(Option<Uuid>, i64)>> = HashMap::new();
    for balance in balances
        .iter()
        .filter(|balance| balance.harvest_id == Some(harvest_id) && balance.quantity != 0)
    {
        positions.entry(balance.product_id).or_default();
        per_product
            .entry(balance.product_id)
            .or_default()
            .push((balance.owner_id, balance.quantity));
    }
    let (settings, names) = if shows_owners {
        let mut owner_ids: Vec<Uuid> = balances
            .iter()
            .filter_map(|balance| balance.owner_id)
            .collect();
        owner_ids.sort();
        owner_ids.dedup();
        let names = if owner_ids.is_empty() {
            HashMap::new()
        } else {
            ports.partners.names(company_id, &owner_ids).await?
        };
        (Some(repositories.settings.get(company_id).await?), names)
    } else {
        (None, HashMap::new())
    };

    let product_ids: Vec<Uuid> = positions.keys().copied().collect();
    let products = if product_ids.is_empty() {
        Vec::new()
    } else {
        ports.products.find(company_id, &product_ids).await?
    };
    let mut lines = Vec::new();
    for (product_id, mut position) in positions {
        let product = products.iter().find(|product| product.id == product_id);
        if product.is_some_and(|product| !product.is_grain()) {
            continue;
        }
        position.company_stock = ports
            .stock
            .quantity(company_id, product_id, None, Some(harvest_id))
            .await?;
        let balances = match settings.as_ref() {
            None => None,
            Some(settings) => {
                let mut owners: Vec<OwnerBalance> = per_product
                    .remove(&product_id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(owner_id, quantity)| OwnerBalance {
                        owner_id,
                        owner_name: owner_id.and_then(|id| names.get(&id).cloned()),
                        quantity,
                        group: if settings.is_house(owner_id) {
                            OwnerGroup::House
                        } else {
                            OwnerGroup::ThirdParty
                        },
                    })
                    .collect();
                owners.sort_by(|a, b| {
                    (
                        a.group,
                        a.owner_id.is_some(),
                        a.owner_name.is_none(),
                        &a.owner_name,
                        a.owner_id,
                    )
                        .cmp(&(
                            b.group,
                            b.owner_id.is_some(),
                            b.owner_name.is_none(),
                            &b.owner_name,
                            b.owner_id,
                        ))
                });
                let total = |group| {
                    checked_sum(
                        owners
                            .iter()
                            .filter(|owner| {
                                owner.group == group
                                    && counts_in_group_total(owner.owner_id, owner.quantity)
                            })
                            .map(|owner| owner.quantity),
                    )
                };
                let (house_total, third_party_total) =
                    (total(OwnerGroup::House)?, total(OwnerGroup::ThirdParty)?);
                let owing_total = checked_sum(
                    owners
                        .iter()
                        .filter(|owner| counts_as_owing(owner.owner_id, owner.quantity))
                        .map(|owner| owner.quantity),
                )?;
                Some(OwnerBalances {
                    owners,
                    house_total,
                    third_party_total,
                    owing_total,
                    silo_total: checked_sum([house_total, third_party_total, owing_total])?,
                })
            }
        };
        lines.push(ProductPosition {
            product_id,
            product_name: product.map(|product| product.name.clone()),
            position,
            balances,
        });
    }
    lines.sort_by(|a, b| {
        (a.product_name.is_none(), &a.product_name, a.product_id).cmp(&(
            b.product_name.is_none(),
            &b.product_name,
            b.product_id,
        ))
    });

    Ok(HarvestPositionResponse {
        partner_contracts: None,
        harvest_id,
        harvest_name: harvest.name,
        closing: None,
        bought: checked_sum(lines.iter().map(|line| line.position.bought.quantity()))?,
        sold: checked_sum(lines.iter().map(|line| line.position.sold.quantity()))?,
        owing_total: settings
            .as_ref()
            .map(|_| {
                checked_sum(
                    lines
                        .iter()
                        .filter_map(|line| line.balances.as_ref())
                        .map(|balances| balances.owing_total),
                )
            })
            .transpose()?,
        silo_total: settings
            .as_ref()
            .map(|_| {
                checked_sum(
                    lines
                        .iter()
                        .filter_map(|line| line.balances.as_ref())
                        .map(|balances| balances.silo_total),
                )
            })
            .transpose()?,
        products: lines,
    })
}

async fn purchases(
    repositories: &Repositories,
    company_id: Uuid,
    harvest_id: Uuid,
) -> Result<Vec<Purchase>, UseCaseError> {
    let filter = PurchaseFilter {
        harvest_id: Some(harvest_id),
        ..PurchaseFilter::default()
    };
    let mut all = Vec::new();
    for number in 1.. {
        let page = PageRequest::new(Some(number), Some(PER_PAGE))?;
        let found = repositories
            .purchases
            .list(company_id, &filter, &page)
            .await?;
        let last = found.items.is_empty();
        all.extend(found.items);
        if last || all.len() as i64 >= found.total {
            break;
        }
    }
    Ok(all)
}

async fn sales(
    repositories: &Repositories,
    company_id: Uuid,
    harvest_id: Uuid,
) -> Result<Vec<Sale>, UseCaseError> {
    let filter = SaleFilter {
        harvest_id: Some(harvest_id),
        ..SaleFilter::default()
    };
    let mut all = Vec::new();
    for number in 1.. {
        let page = PageRequest::new(Some(number), Some(PER_PAGE))?;
        let found = repositories.sales.list(company_id, &filter, &page).await?;
        let last = found.items.is_empty();
        all.extend(found.items);
        if last || all.len() as i64 >= found.total {
            break;
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::entities::purchase::{PurchaseDraft, SpotPrice};
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn purchase(kit: &Kit, product_id: Uuid, harvest_id: Option<Uuid>, count: i64) -> Purchase {
        Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id,
            quantity: sacks(count),
            purchased_on: date("2026-03-10"),
            harvest_id,
        })
        .unwrap()
    }

    fn store_purchase(kit: &Kit, purchase: Purchase) {
        kit.store.seed(|state| state.purchases.push(purchase));
    }

    fn spot(kit: &Kit, count: i64, price: i64) -> Purchase {
        let mut bought = purchase(kit, kit.soybean.id, Some(kit.harvest.id), count);
        bought
            .price_at_spot(SpotPrice::new(Uuid::now_v7(), price, 0).unwrap())
            .unwrap();
        bought
    }

    fn typed_sale(kit: &Kit, count: i64, price: i64) -> Sale {
        let mut sale = kit.sale(kit.buyer, count, "2026-03-11T12:00:00Z");
        sale.price_typed(price, None).unwrap();
        sale
    }

    fn example(kit: &Kit) {
        let c1 = kit.contract(
            ContractKind::Purchase,
            1_500,
            Pricing::ToBeFixed,
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let v1 = kit.contract(
            ContractKind::Sale,
            3_500,
            Pricing::Fixed(12_100),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let mut fixed = purchase(kit, kit.soybean.id, Some(kit.harvest.id), 1_000);
        fixed.price_by_contract(c1.id(), 11_400, None).unwrap();
        store_purchase(kit, fixed);
        store_purchase(kit, spot(kit, 3_000, 11_600));
        kit.store_sale(&typed_sale(kit, 1_500, 11_900));
        let mut delivered = kit.sale(kit.buyer, 1_500, "2026-03-12T12:00:00Z");
        delivered
            .price_by_fixed_contract(v1.id(), 12_100, None)
            .unwrap();
        kit.store_sale(&delivered);
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            None,
            Some(kit.harvest.id),
            sacks(1_000),
        );
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            sacks(800),
        );
    }

    async fn position(kit: &Kit) -> HarvestPositionResponse {
        HarvestPositionUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["finance_report:read"]),
                HarvestPositionRequest {
                    harvest_id: Some(kit.harvest.id),
                },
            )
            .await
            .unwrap()
    }

    fn soybean(response: &HarvestPositionResponse) -> HarvestPosition {
        response.products[0].position
    }

    #[tokio::test]
    async fn the_example_shows_the_averages_the_gain_and_the_result() {
        let kit = Kit::new();
        example(&kit);

        let response = position(&kit).await;

        assert_eq!(response.harvest_name, "Soja 2025/26");
        assert_eq!(response.products.len(), 1);
        assert_eq!(response.products[0].product_name.as_deref(), Some("Soja"));
        let figures = soybean(&response);
        assert_eq!(figures.bought.quantity(), sacks(4_000));
        assert_eq!(figures.bought.average_price(), Some(11_550));
        assert_eq!(figures.sold.quantity(), sacks(3_000));
        assert_eq!(figures.sold.average_price(), Some(12_000));
        assert_eq!(figures.gain_per_sack(), Some(450));
        assert_eq!(figures.gross_result(), Some(1_350_000));
        assert_eq!(figures.to_deliver, sacks(2_000));
        assert_eq!(figures.to_receive, sacks(500));
        assert_eq!(figures.company_stock, sacks(1_000));
        assert_eq!(figures.uncovered().unwrap(), sacks(500));
        assert_eq!(
            (response.bought, response.sold),
            (sacks(4_000), sacks(3_000))
        );
    }

    async fn remainders_by_the_old_loop(kit: &Kit) -> (i64, i64) {
        let filter = ContractFilter {
            harvest_id: Some(kit.harvest.id),
            open: Some(true),
            ..ContractFilter::default()
        };
        let contracts = kit
            .repositories
            .contracts
            .list(
                kit.company_id,
                &filter,
                &PageRequest::new(Some(1), Some(100)).unwrap(),
            )
            .await
            .unwrap()
            .items;
        let ids: Vec<Uuid> = contracts.iter().map(|contract| contract.id()).collect();
        let totals = kit
            .repositories
            .contracts
            .totals(kit.company_id, &ids)
            .await
            .unwrap();
        let (mut to_deliver, mut to_receive) = (0, 0);
        for contract in &contracts {
            let remaining = (contract.quantity() - totals[&contract.id()].delivered).max(0);
            match contract.kind() {
                ContractKind::Sale => to_deliver += remaining,
                ContractKind::Purchase => to_receive += remaining,
            }
        }
        (to_deliver, to_receive)
    }

    #[tokio::test]
    async fn the_aggregate_gives_the_figures_of_the_old_loop_over_the_same_fixtures() {
        use crate::application::usecases::contracts_totals::testing::{
            close, delivered_purchase, delivered_sale_at, purchase_contract, remove, sale_contract,
        };

        let kit = Kit::new();
        example(&kit);
        let over = sale_contract(&kit, 100, Pricing::Fixed(12_000));
        delivered_sale_at(&kit, &over, 130, 12_000);
        let closed = purchase_contract(&kit, 400, Pricing::Fixed(11_000));
        delivered_purchase(&kit, &closed, 100, Some(11_000));
        close(&kit, &closed);
        let removed = sale_contract(&kit, 900, Pricing::Fixed(12_000));
        remove(&kit, &removed);
        purchase_contract(&kit, 250, Pricing::ToBeFixed);

        let (to_deliver, to_receive) = remainders_by_the_old_loop(&kit).await;
        let figures = soybean(&position(&kit).await);

        assert_eq!(figures.to_deliver, to_deliver);
        assert_eq!(figures.to_receive, to_receive);
        assert_eq!(figures.to_deliver, sacks(2_000));
        assert_eq!(figures.to_receive, sacks(750));
    }

    #[tokio::test]
    async fn unpriced_purchases_and_sales_count_apart_from_the_averages() {
        let kit = Kit::new();
        example(&kit);
        store_purchase(
            &kit,
            purchase(&kit, kit.soybean.id, Some(kit.harvest.id), 200),
        );
        let to_fix = kit.contract(
            ContractKind::Sale,
            300,
            Pricing::ToBeFixed,
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let mut waiting = kit.sale(kit.buyer, 300, "2026-03-13T12:00:00Z");
        waiting.allocate_to_be_fixed(to_fix.id(), None).unwrap();
        kit.store_sale(&waiting);

        let figures = soybean(&position(&kit).await);

        assert_eq!(figures.bought.quantity(), sacks(4_200));
        assert_eq!(figures.bought.unpriced(), sacks(200));
        assert_eq!(figures.bought.average_price(), Some(11_550));
        assert_eq!(figures.sold.quantity(), sacks(3_300));
        assert_eq!(figures.sold.unpriced(), sacks(300));
        assert_eq!(figures.sold.average_price(), Some(12_000));
    }

    #[tokio::test]
    async fn canceled_and_reverted_operations_count_in_no_figure() {
        let kit = Kit::new();
        example(&kit);
        for title_kept in [false, true] {
            let mut undone = spot(&kit, 900, 20_000);
            undone.undo(title_kept, None);
            store_purchase(&kit, undone);
            let mut sale = typed_sale(&kit, 900, 1_000);
            sale.undo(title_kept);
            kit.store_sale(&sale);
        }

        let figures = soybean(&position(&kit).await);

        assert_eq!(figures.bought.quantity(), sacks(4_000));
        assert_eq!(figures.bought.average_price(), Some(11_550));
        assert_eq!(figures.sold.quantity(), sacks(3_000));
        assert_eq!(figures.sold.average_price(), Some(12_000));
    }

    #[tokio::test]
    async fn a_closed_or_removed_contract_adds_nothing_to_deliver_or_receive() {
        let kit = Kit::new();
        example(&kit);
        let mut closed = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        closed.close();
        let mut removed = kit.contract(
            ContractKind::Purchase,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnDelivery,
            None,
            None,
        );
        removed.remove();
        kit.store.seed(|state| {
            for contract in state.contracts.iter_mut() {
                if contract.id() == closed.id() {
                    *contract = closed.clone();
                }
                if contract.id() == removed.id() {
                    *contract = removed.clone();
                }
            }
        });

        let figures = soybean(&position(&kit).await);

        assert_eq!(figures.to_deliver, sacks(2_000));
        assert_eq!(figures.to_receive, sacks(500));
    }

    #[tokio::test]
    async fn the_uncovered_turns_to_grain_without_destination_or_covered() {
        let kit = Kit::new();
        example(&kit);
        let set_stock = |count| {
            kit.stock.set(
                kit.company_id,
                kit.soybean.id,
                None,
                Some(kit.harvest.id),
                sacks(count),
            )
        };

        set_stock(2_000);
        assert_eq!(
            soybean(&position(&kit).await).uncovered().unwrap(),
            -sacks(500)
        );
        set_stock(1_500);
        assert_eq!(soybean(&position(&kit).await).uncovered().unwrap(), 0);
    }

    #[tokio::test]
    async fn a_harvest_without_priced_sales_or_purchases_has_no_gain() {
        let kit = Kit::new();
        store_purchase(&kit, spot(&kit, 100, 11_000));
        let only_bought = soybean(&position(&kit).await);
        assert_eq!(only_bought.sold.average_price(), None);
        assert_eq!(only_bought.gain_per_sack(), None);
        assert_eq!(only_bought.gross_result(), None);

        let farm = Kit::new();
        farm.store_sale(&typed_sale(&farm, 100, 11_000));
        let only_sold = soybean(&position(&farm).await);
        assert_eq!(only_sold.bought.average_price(), None);
        assert_eq!(only_sold.gain_per_sack(), None);
        assert_eq!(only_sold.sold.quantity(), sacks(100));
        assert_eq!(only_sold.sold.average_price(), Some(11_000));
    }

    #[tokio::test]
    async fn another_harvest_or_no_harvest_never_enters() {
        let kit = Kit::new();
        example(&kit);
        let mut old = purchase(&kit, kit.soybean.id, Some(kit.old_harvest.id), 700);
        old.price_at_spot(SpotPrice::new(Uuid::now_v7(), 1, 0).unwrap())
            .unwrap();
        store_purchase(&kit, old);
        let mut loose = purchase(&kit, kit.soybean.id, None, 700);
        loose
            .price_at_spot(SpotPrice::new(Uuid::now_v7(), 1, 0).unwrap())
            .unwrap();
        store_purchase(&kit, loose);

        let figures = soybean(&position(&kit).await);

        assert_eq!(figures.bought.quantity(), sacks(4_000));
        assert_eq!(figures.bought.average_price(), Some(11_550));
    }

    #[tokio::test]
    async fn each_product_has_its_own_figures_and_the_harvest_its_totals() {
        let kit = Kit::new();
        example(&kit);
        let mut corn = purchase(&kit, kit.corn.id, Some(kit.harvest.id), 250);
        corn.price_at_spot(SpotPrice::new(Uuid::now_v7(), 6_000, 0).unwrap())
            .unwrap();
        store_purchase(&kit, corn);

        let response = position(&kit).await;

        let names: Vec<_> = response
            .products
            .iter()
            .map(|line| line.product_name.as_deref().unwrap())
            .collect();
        assert_eq!(names, ["Milho", "Soja"]);
        assert_eq!(
            response.products[0].position.bought.average_price(),
            Some(6_000)
        );
        assert_eq!(
            response.products[1].position.bought.average_price(),
            Some(11_550)
        );
        assert_eq!(response.bought, sacks(4_250));
        assert_eq!(response.sold, sacks(3_000));
    }

    #[tokio::test]
    async fn a_negative_gain_is_a_loss() {
        let kit = Kit::new();
        store_purchase(&kit, spot(&kit, 1_000, 11_400));
        store_purchase(&kit, spot(&kit, 3_000, 11_600));
        kit.store_sale(&typed_sale(&kit, 3_000, 11_000));

        let figures = soybean(&position(&kit).await);

        assert_eq!(figures.gain_per_sack(), Some(-550));
        assert_eq!(figures.gross_result(), Some(-1_650_000));
    }

    #[tokio::test]
    async fn needs_the_permission_a_harvest_of_the_company_and_a_harvest_id() {
        let kit = Kit::new();
        let usecase = HarvestPositionUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["purchase:read", "sale:read", "contract:read"]),
                    HarvestPositionRequest {
                        harvest_id: Some(kit.harvest.id)
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("finance_report:read"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    HarvestPositionRequest {
                        harvest_id: Some(Uuid::now_v7())
                    }
                )
                .await,
            Err(UseCaseError::NotFound("harvest"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.owner(), HarvestPositionRequest { harvest_id: None })
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "harvest_id",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_purchase_with_the_funrural_withheld_counts_at_its_gross_price() {
        let kit = Kit::new();
        example(&kit);
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let mut withheld = spot(&kit, 3_000, 11_600);
        withheld.withhold(&[funrural]).unwrap();
        assert!(withheld.withheld_value().unwrap() > 0);
        store_purchase(&kit, withheld);

        let figures = soybean(&position(&kit).await);

        assert_eq!(figures.bought.quantity(), sacks(7_000));
        assert_eq!(figures.bought.average_price(), Some(11_571));
        assert_eq!(figures.gain_per_sack(), Some(429));
        assert_eq!(figures.gross_result(), Some(1_285_714));
    }

    #[tokio::test]
    async fn reads_every_page_of_purchases_sales_and_contracts() {
        let kit = Kit::new();
        for _ in 0..250 {
            store_purchase(&kit, spot(&kit, 1, 11_600));
            kit.store_sale(&typed_sale(&kit, 1, 12_000));
        }
        for _ in 0..150 {
            kit.contract(
                ContractKind::Sale,
                10,
                Pricing::Fixed(12_100),
                PaymentModality::OnDelivery,
                None,
                None,
            );
        }

        let figures = soybean(&position(&kit).await);

        assert_eq!(figures.bought.quantity(), sacks(250));
        assert_eq!(figures.sold.quantity(), sacks(250));
        assert_eq!(figures.to_deliver, sacks(1_500));
        assert_eq!(figures.gross_result(), Some(100_000));
    }

    fn owners_example(kit: &Kit) -> (Uuid, Uuid, Uuid) {
        example(kit);
        let (marco, carlito, pedro) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        kit.partners.set(kit.company_id, marco, "Marco");
        kit.partners.set(kit.company_id, carlito, "Carlito");
        kit.partners.set(kit.company_id, pedro, "Pedro");
        for (owner, count) in [(marco, 20_210), (carlito, 15_351), (pedro, 1_200)] {
            kit.stock.set(
                kit.company_id,
                kit.soybean.id,
                Some(owner),
                Some(kit.harvest.id),
                sacks(count),
            );
        }
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(pedro),
            Some(kit.old_harvest.id),
            sacks(999),
        );
        let mut settings =
            crate::enterprise::entities::settings::Settings::defaults(kit.company_id);
        settings.set_shareholders(vec![marco, carlito]);
        kit.store.seed(|state| state.settings.push(settings));
        (marco, carlito, pedro)
    }

    async fn position_as(kit: &Kit, granted: &[&str]) -> HarvestPositionResponse {
        HarvestPositionUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(granted),
                HarvestPositionRequest {
                    harvest_id: Some(kit.harvest.id),
                },
            )
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn the_partner_contracts_section_shows_to_the_owner_and_partner_contract_read_only() {
        use crate::application::usecases::partner_contract::fixtures::{link, ready, registered};

        let kit = ready();
        let open = registered(&kit).await;
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        link(&kit, &withdrawal, &open);
        let usecase = HarvestPositionUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let ask = |actor: Actor| {
            let usecase = &usecase;
            let harvest_id = kit.harvest.id;
            async move {
                usecase
                    .handle(
                        &actor,
                        HarvestPositionRequest {
                            harvest_id: Some(harvest_id),
                        },
                    )
                    .await
                    .unwrap()
            }
        };

        let owner = ask(kit.owner()).await;
        let reader = ask(kit.member(&["finance_report:read", "partner_contract:read"])).await;
        let report_only = ask(kit.member(&["finance_report:read"])).await;
        let assistant = ask(kit.owner().with_assistant_connection(Uuid::now_v7())).await;

        let section = owner.partner_contracts.clone().unwrap();
        assert_eq!(reader.partner_contracts, owner.partner_contracts);
        assert_eq!(section.len(), 1);
        assert_eq!(section[0].contracts.len(), 1);
        let line = &section[0].contracts[0];
        assert_eq!((line.quantity, line.delivered), (sacks(1_000), sacks(300)));
        assert_eq!(line.to_deliver, sacks(700));
        assert_eq!(section[0].to_deliver, sacks(700));
        assert!(report_only.partner_contracts.is_none());
        assert!(assistant.partner_contracts.is_none());
    }

    #[tokio::test]
    async fn partner_contracts_change_no_company_figure() {
        use crate::application::usecases::partner_contract::fixtures::{link, ready, registered};

        let kit = ready();
        example(&kit);
        let without = position_as(&kit, &["finance_report:read", "stock_balance:read"]).await;

        let contract = registered(&kit).await;
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        link(&kit, &withdrawal, &contract);
        let with = position_as(&kit, &["finance_report:read", "stock_balance:read"]).await;

        assert_eq!(with.products, without.products);
        assert_eq!(with.bought, without.bought);
        assert_eq!(with.sold, without.sold);
        assert_eq!(with.owing_total, without.owing_total);
        assert_eq!(with.silo_total, without.silo_total);
    }

    #[tokio::test]
    async fn lists_each_owner_of_the_house_then_the_third_parties_with_the_totals() {
        let kit = Kit::new();
        let (marco, carlito, pedro) = owners_example(&kit);

        let response = position_as(&kit, &["finance_report:read", "stock_balance:read"]).await;

        let balances = response.products[0].balances.clone().unwrap();
        let owners: Vec<_> = balances
            .owners
            .iter()
            .map(|owner| (owner.owner_id, owner.group, owner.quantity))
            .collect();
        assert_eq!(
            owners,
            [
                (None, OwnerGroup::House, sacks(1_000)),
                (Some(carlito), OwnerGroup::House, sacks(15_351)),
                (Some(marco), OwnerGroup::House, sacks(20_210)),
                (Some(kit.producer), OwnerGroup::ThirdParty, sacks(800)),
                (Some(pedro), OwnerGroup::ThirdParty, sacks(1_200)),
            ]
        );
        assert_eq!(balances.owners[1].owner_name.as_deref(), Some("Carlito"));
        assert_eq!(balances.owners[0].owner_name, None);
        assert_eq!(balances.house_total, sacks(36_561));
        assert_eq!(balances.third_party_total, sacks(2_000));
        assert_eq!(balances.silo_total, sacks(38_561));
        assert_eq!(response.silo_total, Some(sacks(38_561)));
    }

    #[tokio::test]
    async fn a_negative_balance_enters_the_owners_as_owing_and_the_silo_is_net() {
        let kit = Kit::new();
        let (marco, _carlito, pedro) = owners_example(&kit);
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(pedro),
            Some(kit.harvest.id),
            -sacks(300),
        );
        let ana = Uuid::now_v7();
        kit.partners.set(kit.company_id, ana, "Ana");
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(ana),
            Some(kit.harvest.id),
            -sacks(50),
        );

        let response = position_as(&kit, &["finance_report:read", "stock_balance:read"]).await;

        let balances = response.products[0].balances.clone().unwrap();
        let negatives: Vec<_> = balances
            .owners
            .iter()
            .filter(|owner| owner.quantity < 0)
            .map(|owner| (owner.owner_id, owner.group, owner.quantity))
            .collect();
        assert_eq!(
            negatives,
            [
                (Some(ana), OwnerGroup::ThirdParty, -sacks(50)),
                (Some(pedro), OwnerGroup::ThirdParty, -sacks(300)),
            ]
        );
        assert!(
            balances
                .owners
                .iter()
                .any(|owner| owner.owner_id == Some(marco))
        );
        assert_eq!(balances.house_total, sacks(36_561));
        assert_eq!(balances.third_party_total, sacks(800));
        assert_eq!(balances.owing_total, -sacks(350));
        assert_eq!(balances.silo_total, sacks(37_011));
        assert_eq!(response.owing_total, Some(-sacks(350)));
        assert_eq!(response.silo_total, Some(sacks(37_011)));
    }

    const NEGATIVE_406_90: i64 = -24_414_000;

    #[tokio::test]
    async fn a_negative_company_balance_lowers_the_house_and_never_enters_owing() {
        let kit = Kit::new();
        owners_example(&kit);
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            None,
            Some(kit.harvest.id),
            NEGATIVE_406_90,
        );

        let response = position_as(&kit, &["finance_report:read", "stock_balance:read"]).await;

        let product = &response.products[0];
        let balances = product.balances.clone().unwrap();
        assert_eq!(product.position.company_stock, NEGATIVE_406_90);
        assert_eq!(
            product.position.uncovered().unwrap(),
            sacks(2_000) - (NEGATIVE_406_90 + sacks(500))
        );
        assert_eq!(
            (
                balances.owners[0].owner_id,
                balances.owners[0].group,
                balances.owners[0].quantity
            ),
            (None, OwnerGroup::House, NEGATIVE_406_90)
        );
        assert_eq!(balances.house_total, sacks(35_561) + NEGATIVE_406_90);
        assert_eq!(balances.third_party_total, sacks(2_000));
        assert_eq!(balances.owing_total, 0);
        assert_eq!(balances.silo_total, sacks(37_561) + NEGATIVE_406_90);
        assert_eq!(response.owing_total, Some(0));
        assert_eq!(response.silo_total, Some(sacks(37_561) + NEGATIVE_406_90));
    }

    #[tokio::test]
    async fn with_a_negative_company_balance_owing_counts_only_the_partners() {
        let kit = Kit::new();
        let (_marco, _carlito, pedro) = owners_example(&kit);
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            None,
            Some(kit.harvest.id),
            NEGATIVE_406_90,
        );
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(pedro),
            Some(kit.harvest.id),
            -sacks(300),
        );

        let response = position_as(&kit, &["finance_report:read", "stock_balance:read"]).await;

        let balances = response.products[0].balances.clone().unwrap();
        assert_eq!(balances.owing_total, -sacks(300));
        assert_eq!(balances.house_total, sacks(35_561) + NEGATIVE_406_90);
        assert_eq!(
            balances.silo_total,
            sacks(35_561) + NEGATIVE_406_90 + sacks(800) - sacks(300)
        );
        assert_eq!(response.owing_total, Some(-sacks(300)));
    }

    #[tokio::test]
    async fn without_owing_the_total_is_zero_and_without_stock_balance_read_it_is_hidden() {
        let kit = Kit::new();
        owners_example(&kit);

        let with = position_as(&kit, &["finance_report:read", "stock_balance:read"]).await;
        let without = position_as(&kit, &["finance_report:read"]).await;

        assert_eq!(with.owing_total, Some(0));
        assert_eq!(with.products[0].balances.as_ref().unwrap().owing_total, 0);
        assert_eq!(without.owing_total, None);
    }

    #[tokio::test]
    async fn without_stock_balance_read_the_position_comes_without_the_owners() {
        let kit = Kit::new();
        owners_example(&kit);

        let response = position_as(&kit, &["finance_report:read"]).await;

        assert_eq!(response.products[0].balances, None);
        assert_eq!(response.silo_total, None);
        assert_eq!(response.products[0].position.company_stock, sacks(1_000));
    }

    #[tokio::test]
    async fn a_product_with_only_a_balance_in_the_harvest_has_its_block() {
        let kit = Kit::new();
        kit.stock.set(
            kit.company_id,
            kit.corn.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            sacks(50),
        );

        let response = position_as(&kit, &["finance_report:read", "stock_balance:read"]).await;

        assert_eq!(response.products.len(), 1);
        assert_eq!(response.products[0].product_id, kit.corn.id);
        assert_eq!(
            response.products[0]
                .balances
                .as_ref()
                .unwrap()
                .third_party_total,
            sacks(50)
        );
    }

    #[tokio::test]
    async fn opening_the_position_writes_nothing() {
        let kit = Kit::new();
        example(&kit);

        position(&kit).await;

        assert_eq!(kit.store.commits(), 0);
        assert!(kit.store.actions().is_empty());
    }
}

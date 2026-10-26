use std::collections::BTreeMap;

use shared_kernel::{Actor, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::contract_repository::ContractFilter;
use crate::application::repositories::traits::purchase_repository::PurchaseFilter;
use crate::application::repositories::traits::sale_repository::SaleFilter;
use crate::application::usecases::{Ports, Repositories, invalid};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::harvest_position::HarvestPosition;

const PER_PAGE: u32 = 100;

pub struct HarvestPositionRequest {
    pub harvest_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductPosition {
    pub product_id: Uuid,
    pub product_name: Option<String>,
    pub position: HarvestPosition,
}

pub struct HarvestPositionResponse {
    pub harvest_id: Uuid,
    pub harvest_name: String,
    pub products: Vec<ProductPosition>,
    pub bought: i64,
    pub sold: i64,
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

        let mut positions: BTreeMap<Uuid, HarvestPosition> = BTreeMap::new();
        for purchase in self.purchases(company_id, harvest_id).await? {
            if counts(purchase.status()) {
                let item = purchase.item();
                positions
                    .entry(purchase.product_id())
                    .or_default()
                    .bought
                    .add(item.quantity(), item.value());
            }
        }
        for sale in self.sales(company_id, harvest_id).await? {
            if counts(sale.status()) {
                let position = positions.entry(sale.product_id()).or_default();
                for item in sale.items() {
                    position.sold.add(item.quantity(), item.value());
                }
            }
        }
        let contracts = self.contracts(company_id, harvest_id).await?;
        let ids: Vec<Uuid> = contracts.iter().map(Contract::id).collect();
        let totals = if ids.is_empty() {
            Default::default()
        } else {
            self.repositories.contracts.totals(company_id, &ids).await?
        };
        for contract in &contracts {
            let delivered = totals
                .get(&contract.id())
                .map_or(0, |totals| totals.delivered);
            let remaining = (contract.quantity() - delivered).max(0);
            let position = positions.entry(contract.product_id()).or_default();
            match contract.kind() {
                ContractKind::Sale => position.to_deliver += remaining,
                ContractKind::Purchase => position.to_receive += remaining,
            }
        }

        let product_ids: Vec<Uuid> = positions.keys().copied().collect();
        let products = if product_ids.is_empty() {
            Vec::new()
        } else {
            self.ports.products.find(company_id, &product_ids).await?
        };
        let mut lines = Vec::new();
        for (product_id, mut position) in positions {
            let product = products.iter().find(|product| product.id == product_id);
            if product.is_some_and(|product| !product.is_grain()) {
                continue;
            }
            position.company_stock = self
                .ports
                .stock
                .quantity(company_id, product_id, None, Some(harvest_id))
                .await?;
            lines.push(ProductPosition {
                product_id,
                product_name: product.map(|product| product.name.clone()),
                position,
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
            harvest_id,
            harvest_name: harvest.name,
            bought: lines
                .iter()
                .map(|line| line.position.bought.quantity())
                .sum(),
            sold: lines.iter().map(|line| line.position.sold.quantity()).sum(),
            products: lines,
        })
    }

    async fn purchases(
        &self,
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
            let found = self
                .repositories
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

    async fn sales(&self, company_id: Uuid, harvest_id: Uuid) -> Result<Vec<Sale>, UseCaseError> {
        let filter = SaleFilter {
            harvest_id: Some(harvest_id),
            ..SaleFilter::default()
        };
        let mut all = Vec::new();
        for number in 1.. {
            let page = PageRequest::new(Some(number), Some(PER_PAGE))?;
            let found = self
                .repositories
                .sales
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

    async fn contracts(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Vec<Contract>, UseCaseError> {
        let filter = ContractFilter {
            harvest_id: Some(harvest_id),
            open: Some(true),
            ..ContractFilter::default()
        };
        let mut all = Vec::new();
        for number in 1.. {
            let page = PageRequest::new(Some(number), Some(PER_PAGE))?;
            let found = self
                .repositories
                .contracts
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
        sale.price_typed(price).unwrap();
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
        delivered.price_by_fixed_contract(v1.id(), 12_100).unwrap();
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
        assert_eq!(figures.uncovered(), sacks(500));
        assert_eq!(
            (response.bought, response.sold),
            (sacks(4_000), sacks(3_000))
        );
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
        waiting.allocate_to_be_fixed(to_fix.id()).unwrap();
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
        assert_eq!(soybean(&position(&kit).await).uncovered(), -sacks(500));
        set_stock(1_500);
        assert_eq!(soybean(&position(&kit).await).uncovered(), 0);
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

    #[tokio::test]
    async fn opening_the_position_writes_nothing() {
        let kit = Kit::new();
        example(&kit);

        position(&kit).await;

        assert_eq!(kit.store.commits(), 0);
        assert!(kit.store.actions().is_empty());
    }
}

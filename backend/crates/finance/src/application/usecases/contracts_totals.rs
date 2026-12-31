use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::contract_repository::{
    AggregateFigure, ContractFilter, ContractGroupTotals,
};
use crate::application::usecases::contract::list::ContractFilterInput;
use crate::application::usecases::{Ports, Repositories, invalid};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::value_left::ValueLeft;

pub struct ContractsTotalsRequest {
    pub company_kind: CompanyKind,
    pub filter: ContractFilterInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Figure {
    pub quantity: i64,
    pub value: Option<i64>,
    pub unpriced_quantity: i64,
}

impl From<AggregateFigure> for Figure {
    fn from(figure: AggregateFigure) -> Self {
        Self {
            quantity: figure.quantity,
            value: figure.value,
            unpriced_quantity: figure.unpriced_quantity,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Side {
    pub contracted: Figure,
    pub to_move: Figure,
    /// Not in the figures above.
    pub by_value: ValueLeft,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenSides {
    pub sale: Option<Side>,
    pub purchase: Option<Side>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosedSides {
    pub sale: Option<Figure>,
    pub purchase: Option<Figure>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    SaleOver,
    PurchaseOver,
    Balanced,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::SaleOver => "sale_over",
            Direction::PurchaseOver => "purchase_over",
            Direction::Balanced => "balanced",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Basis {
    pub direction: Direction,
    pub difference: i64,
}

impl Basis {
    fn of(sale: i64, purchase: i64) -> Self {
        let direction = match sale.cmp(&purchase) {
            std::cmp::Ordering::Greater => Direction::SaleOver,
            std::cmp::Ordering::Less => Direction::PurchaseOver,
            std::cmp::Ordering::Equal => Direction::Balanced,
        };
        Self {
            direction,
            difference: sale.abs_diff(purchase).try_into().unwrap_or(i64::MAX),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Situation {
    pub contracted: Basis,
    pub to_move: Basis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SituationUnavailable {
    Farm,
    KindFilter,
    ClosedOnly,
}

impl SituationUnavailable {
    pub fn as_str(self) -> &'static str {
        match self {
            SituationUnavailable::Farm => "farm",
            SituationUnavailable::KindFilter => "kind_filter",
            SituationUnavailable::ClosedOnly => "closed_only",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductTotals {
    pub product_id: Uuid,
    pub product_name: String,
    pub open: OpenSides,
    pub closed: ClosedSides,
    pub situation: Option<Situation>,
    pub has_closed: bool,
    pub situation_unavailable: Option<SituationUnavailable>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvestTotals {
    pub harvest_id: Uuid,
    pub harvest_name: String,
    pub products: Vec<ProductTotals>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractsTotalsResponse {
    pub company_kind: CompanyKind,
    pub groups: Vec<HarvestTotals>,
}

pub struct ContractsTotalsUseCase {
    repositories: Repositories,
    ports: Ports,
}

struct Visible {
    open: bool,
    closed: bool,
    sale: bool,
    purchase: bool,
}

#[derive(Default)]
struct Cell {
    sale_open: Option<Side>,
    purchase_open: Option<Side>,
    sale_closed: Option<AggregateFigure>,
    purchase_closed: Option<AggregateFigure>,
    has_closed: bool,
}

impl ContractsTotalsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ContractsTotalsRequest,
    ) -> Result<ContractsTotalsResponse, UseCaseError> {
        actor.require("contract:read")?;
        let company_id = actor.company_id();
        let company_kind = request.company_kind;
        let mut filter = request.filter.into_filter()?;
        if filter.removed {
            return Err(invalid("status", "Situação inválida: use open ou closed."));
        }
        let farm = company_kind == CompanyKind::Farm;
        if farm {
            filter.kind = Some(ContractKind::Sale);
        }
        self.check_references(company_id, &filter).await?;

        let visible = Visible {
            open: filter.open != Some(false),
            closed: filter.open != Some(true),
            sale: filter.kind != Some(ContractKind::Purchase),
            purchase: !farm && filter.kind != Some(ContractKind::Sale),
        };
        let rows = self
            .repositories
            .contracts
            .aggregate(company_id, &filter)
            .await?;
        let unavailable = if farm {
            Some(SituationUnavailable::Farm)
        } else if !visible.open {
            Some(SituationUnavailable::ClosedOnly)
        } else if !(visible.sale && visible.purchase) {
            Some(SituationUnavailable::KindFilter)
        } else {
            None
        };

        let mut cells: BTreeMap<(Uuid, Uuid), Cell> = BTreeMap::new();
        for row in &rows {
            let cell = cells.entry((row.harvest_id, row.product_id)).or_default();
            apply(cell, row, &visible);
        }
        let harvest_ids: Vec<Uuid> = cells.keys().map(|(harvest, _)| *harvest).collect();
        let product_ids: Vec<Uuid> = cells.keys().map(|(_, product)| *product).collect();
        let harvests = if cells.is_empty() {
            Vec::new()
        } else {
            self.ports.harvests.find(company_id, &harvest_ids).await?
        };
        let products: HashMap<Uuid, String> = if cells.is_empty() {
            HashMap::new()
        } else {
            self.ports
                .products
                .find(company_id, &product_ids)
                .await?
                .into_iter()
                .map(|product| (product.id, product.name))
                .collect()
        };

        let mut groups: BTreeMap<Uuid, Vec<ProductTotals>> = BTreeMap::new();
        for ((harvest_id, product_id), cell) in cells {
            groups.entry(harvest_id).or_default().push(product_totals(
                product_id,
                products.get(&product_id).cloned().unwrap_or_default(),
                cell,
                &visible,
                unavailable,
            ));
        }
        let mut groups: Vec<(Option<chrono::NaiveDate>, HarvestTotals)> = groups
            .into_iter()
            .map(|(harvest_id, mut products)| {
                products.sort_by(|a, b| {
                    (&a.product_name, a.product_id).cmp(&(&b.product_name, b.product_id))
                });
                let info = harvests.iter().find(|harvest| harvest.id == harvest_id);
                (
                    info.map(|harvest| harvest.starts_on),
                    HarvestTotals {
                        harvest_id,
                        harvest_name: info.map(|harvest| harvest.name.clone()).unwrap_or_default(),
                        products,
                    },
                )
            })
            .collect();
        groups.sort_by(|(a_start, a), (b_start, b)| {
            (Reverse(a_start), &a.harvest_name, a.harvest_id).cmp(&(
                Reverse(b_start),
                &b.harvest_name,
                b.harvest_id,
            ))
        });
        Ok(ContractsTotalsResponse {
            company_kind,
            groups: groups.into_iter().map(|(_, group)| group).collect(),
        })
    }

    async fn check_references(
        &self,
        company_id: Uuid,
        filter: &ContractFilter,
    ) -> Result<(), UseCaseError> {
        if let Some(harvest_id) = filter.harvest_id
            && self
                .ports
                .harvests
                .find(company_id, &[harvest_id])
                .await?
                .is_empty()
        {
            return Err(UseCaseError::NotFound("harvest"));
        }
        if let Some(product_id) = filter.product_id
            && self
                .ports
                .products
                .find(company_id, &[product_id])
                .await?
                .is_empty()
        {
            return Err(UseCaseError::NotFound("product"));
        }
        for partner_id in [filter.partner_id, filter.broker_id].into_iter().flatten() {
            if !self.ports.partners.exists(company_id, partner_id).await? {
                return Err(UseCaseError::NotFound("partner"));
            }
        }
        Ok(())
    }
}

fn apply(cell: &mut Cell, row: &ContractGroupTotals, visible: &Visible) {
    let sale = row.kind == ContractKind::Sale;
    if !row.open {
        cell.has_closed = true;
    }
    let side = Side {
        contracted: row.contracted.into(),
        to_move: row.to_move.into(),
        by_value: row.by_value,
    };
    match (sale, row.open) {
        (true, true) if visible.open => cell.sale_open = Some(side),
        (false, true) if visible.open => cell.purchase_open = Some(side),
        (true, false) if visible.closed => cell.sale_closed = Some(row.contracted),
        (false, false) if visible.closed => cell.purchase_closed = Some(row.contracted),
        _ => {}
    }
}

fn product_totals(
    product_id: Uuid,
    product_name: String,
    cell: Cell,
    visible: &Visible,
    unavailable: Option<SituationUnavailable>,
) -> ProductTotals {
    let zero = Side {
        contracted: AggregateFigure::ZERO.into(),
        to_move: AggregateFigure::ZERO.into(),
        by_value: ValueLeft::default(),
    };
    let open_side =
        |shown: bool, found: Option<Side>| (visible.open && shown).then(|| found.unwrap_or(zero));
    let closed_side = |shown: bool, found: Option<AggregateFigure>| {
        (visible.closed && shown).then(|| found.unwrap_or(AggregateFigure::ZERO).into())
    };
    let open = OpenSides {
        sale: open_side(visible.sale, cell.sale_open),
        purchase: open_side(visible.purchase, cell.purchase_open),
    };
    let situation = match (unavailable, open.sale, open.purchase) {
        (None, Some(sale), Some(purchase)) => Some(Situation {
            contracted: Basis::of(sale.contracted.quantity, purchase.contracted.quantity),
            to_move: Basis::of(sale.to_move.quantity, purchase.to_move.quantity),
        }),
        _ => None,
    };
    ProductTotals {
        product_id,
        product_name,
        open,
        closed: ClosedSides {
            sale: closed_side(visible.sale, cell.sale_closed),
            purchase: closed_side(visible.purchase, cell.purchase_closed),
        },
        situation,
        has_closed: cell.has_closed,
        situation_unavailable: if situation.is_none() {
            unavailable
        } else {
            None
        },
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::entities::contract::{Contract, ContractTerms};
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
    use crate::enterprise::entities::sale::Sale;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    pub fn close(kit: &Kit, contract: &Contract) {
        kit.store.seed(|state| {
            for stored in state.contracts.iter_mut() {
                if stored.id() == contract.id() {
                    stored.close();
                }
            }
        });
    }

    pub fn remove(kit: &Kit, contract: &Contract) {
        kit.store.seed(|state| {
            for stored in state.contracts.iter_mut() {
                if stored.id() == contract.id() {
                    stored.remove();
                }
            }
        });
    }

    pub fn sale_contract(kit: &Kit, count: i64, pricing: Pricing) -> Contract {
        let modality = if pricing.is_to_be_fixed() {
            PaymentModality::OnFixation
        } else {
            PaymentModality::OnDelivery
        };
        kit.contract(
            ContractKind::Sale,
            count,
            pricing,
            modality,
            pricing.is_to_be_fixed().then_some(0),
            None,
        )
    }

    pub fn purchase_contract(kit: &Kit, count: i64, pricing: Pricing) -> Contract {
        let modality = if pricing.is_to_be_fixed() {
            PaymentModality::OnFixation
        } else {
            PaymentModality::OnDelivery
        };
        kit.contract(
            ContractKind::Purchase,
            count,
            pricing,
            modality,
            pricing.is_to_be_fixed().then_some(0),
            None,
        )
    }

    pub fn other_product_contract(
        kit: &Kit,
        kind: ContractKind,
        count: i64,
        price: i64,
    ) -> Contract {
        let contract = Contract::new(
            kit.company_id,
            ContractTerms {
                kind,
                partner_id: if kind == ContractKind::Sale {
                    kit.buyer
                } else {
                    kit.producer
                },
                product_id: kit.corn.id,
                harvest_id: kit.corn_harvest.id,
                quantity: Some(sacks(count)),
                agreed_value: None,
                pricing: Pricing::Fixed(price),
                premium: None,
                payment_modality: PaymentModality::OnDelivery,
                payment_term_days: None,
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap();
        kit.store
            .seed(|state| state.contracts.push(contract.clone()));
        contract
    }

    /// An open contract of the product soybean by value, at R$ 120,00.
    pub fn by_value(kit: &Kit, kind: ContractKind, agreed_value: i64) -> Contract {
        let contract = kit
            .contract(
                kind,
                1,
                Pricing::Fixed(12_000),
                PaymentModality::OnDelivery,
                None,
                None,
            )
            .by_value(agreed_value);
        kit.store.seed(|state| {
            state
                .contracts
                .retain(|stored| stored.id() != contract.id());
            state.contracts.push(contract.clone());
        });
        contract
    }

    pub fn delivered_purchase(
        kit: &Kit,
        contract: &Contract,
        count: i64,
        price: Option<i64>,
    ) -> Purchase {
        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(count),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        if let Some(price) = price {
            purchase
                .price_by_contract(contract.id(), price, None)
                .unwrap();
        }
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        purchase
    }

    pub fn delivered_sale_at(kit: &Kit, contract: &Contract, count: i64, price: i64) -> Sale {
        let mut sale = kit.sale(kit.buyer, count, "2026-03-12T12:00:00Z");
        sale.price_by_fixed_contract(contract.id(), price, None)
            .unwrap();
        kit.store_sale(&sale);
        sale
    }

    pub fn example(kit: &Kit) {
        let v1 = sale_contract(kit, 3_500, Pricing::Fixed(12_000));
        let v2 = sale_contract(kit, 1_000, Pricing::ToBeFixed);
        let c1 = purchase_contract(kit, 1_500, Pricing::Fixed(11_500));
        purchase_contract(kit, 2_000, Pricing::ToBeFixed);
        let c3 = purchase_contract(kit, 800, Pricing::ToBeFixed);
        let v9 = sale_contract(kit, 5_000, Pricing::Fixed(12_000));
        kit.fixation(&v2, 600, 11_800, "2026-03-01");
        delivered_sale_at(kit, &v1, 1_500, 12_000);
        delivered_purchase(kit, &c1, 1_000, Some(11_500));
        delivered_purchase(kit, &c3, 800, Some(11_400));
        close(kit, &c3);
        remove(kit, &v9);
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::enterprise::value_objects::pricing::Pricing;

    fn input() -> ContractFilterInput {
        ContractFilterInput {
            kind: None,
            partner_id: None,
            product_id: None,
            harvest_id: None,
            payment_modality: None,
            status: None,
            number: None,
            broker_id: None,
            signed: None,
            complete: None,
        }
    }

    fn status(value: &str) -> ContractFilterInput {
        ContractFilterInput {
            status: Some(value.to_string()),
            ..input()
        }
    }

    async fn totals_for(
        kit: &Kit,
        company_kind: CompanyKind,
        filter: ContractFilterInput,
    ) -> ContractsTotalsResponse {
        ContractsTotalsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["contract:read"]),
                ContractsTotalsRequest {
                    company_kind,
                    filter,
                },
            )
            .await
            .unwrap()
    }

    async fn totals(kit: &Kit, filter: ContractFilterInput) -> ContractsTotalsResponse {
        totals_for(kit, CompanyKind::GrainMerchant, filter).await
    }

    fn figure(sacks_count: i64, value: i64, unpriced: i64) -> Figure {
        Figure {
            quantity: sacks(sacks_count),
            value: Some(value),
            unpriced_quantity: sacks(unpriced),
        }
    }

    fn soybean(response: &ContractsTotalsResponse) -> &ProductTotals {
        assert_eq!(response.groups.len(), 1);
        assert_eq!(response.groups[0].products.len(), 1);
        &response.groups[0].products[0]
    }

    #[tokio::test]
    async fn the_specs_example_gives_the_sides_the_closed_figures_and_the_situation() {
        let kit = Kit::new();
        example(&kit);

        let response = totals(&kit, input()).await;

        assert_eq!(response.company_kind, CompanyKind::GrainMerchant);
        assert_eq!(response.groups[0].harvest_name, "Soja 2025/26");
        let product = soybean(&response);
        assert_eq!(product.product_name, "Soja");
        let sale = product.open.sale.unwrap();
        assert_eq!(sale.contracted, figure(4_500, 49_080_000, 400));
        assert_eq!(sale.to_move, figure(3_000, 31_080_000, 400));
        let purchase = product.open.purchase.unwrap();
        assert_eq!(purchase.contracted, figure(3_500, 17_250_000, 2_000));
        assert_eq!(purchase.to_move, figure(2_500, 5_750_000, 2_000));
        assert_eq!(product.closed.purchase, Some(figure(800, 9_120_000, 0)));
        assert_eq!(product.closed.sale, Some(figure(0, 0, 0)));
        let situation = product.situation.unwrap();
        assert_eq!(situation.contracted.direction, Direction::SaleOver);
        assert_eq!(situation.contracted.difference, sacks(1_000));
        assert_eq!(situation.to_move.direction, Direction::SaleOver);
        assert_eq!(situation.to_move.difference, sacks(500));
        assert!(product.has_closed);
        assert_eq!(product.situation_unavailable, None);
    }

    #[tokio::test]
    async fn contracts_by_value_show_only_what_is_left_and_apart_from_the_sacas() {
        let kit = Kit::new();
        example(&kit);
        let before = totals(&kit, input()).await;
        let sale = by_value(&kit, ContractKind::Sale, 10_000_000);
        delivered_sale_at(&kit, &sale, 100, 12_000);
        by_value(&kit, ContractKind::Sale, 5_000_000);
        let complete = by_value(&kit, ContractKind::Sale, 1_000_000);
        delivered_sale_at(&kit, &complete, 100, 12_000);
        let closed = by_value(&kit, ContractKind::Sale, 9_000_000);
        close(&kit, &closed);
        by_value(&kit, ContractKind::Purchase, 6_400_000);

        let response = totals(&kit, input()).await;

        let (product, before) = (soybean(&response), soybean(&before));
        let (sale, sale_before) = (product.open.sale.unwrap(), before.open.sale.unwrap());
        assert_eq!(sale.contracted, sale_before.contracted);
        assert_eq!(sale.to_move, sale_before.to_move);
        assert_eq!(sale_before.by_value, ValueLeft::default());
        assert_eq!(
            sale.by_value,
            ValueLeft {
                contracts: 2,
                value: 13_800_000
            }
        );
        assert_eq!(
            product.open.purchase.unwrap().by_value,
            ValueLeft {
                contracts: 1,
                value: 6_400_000
            }
        );
        assert_eq!(product.closed, before.closed);
        assert_eq!(product.situation, before.situation);
    }

    #[tokio::test]
    async fn open_only_nulls_the_closed_section_and_says_there_are_closed_ones() {
        let kit = Kit::new();
        example(&kit);

        let response = totals(&kit, status("open")).await;

        let product = soybean(&response);
        assert_eq!(
            product.closed,
            ClosedSides {
                sale: None,
                purchase: None
            }
        );
        assert!(product.open.sale.is_some() && product.open.purchase.is_some());
        assert!(product.situation.is_some());
        assert!(product.has_closed);
    }

    #[tokio::test]
    async fn closed_only_nulls_the_open_section_and_the_situation() {
        let kit = Kit::new();
        example(&kit);

        let response = totals(&kit, status("closed")).await;

        let product = soybean(&response);
        assert_eq!(
            product.open,
            OpenSides {
                sale: None,
                purchase: None
            }
        );
        assert_eq!(product.closed.purchase, Some(figure(800, 9_120_000, 0)));
        assert_eq!(product.situation, None);
        assert_eq!(
            product.situation_unavailable,
            Some(SituationUnavailable::ClosedOnly)
        );
        assert!(product.has_closed);
    }

    #[tokio::test]
    async fn a_product_with_only_closed_contracts_still_has_its_group_with_open_zeros() {
        let kit = Kit::new();
        let sold = sale_contract(&kit, 100, Pricing::Fixed(12_000));
        close(&kit, &sold);

        let response = totals(&kit, status("open")).await;

        let product = soybean(&response);
        let sale = product.open.sale.unwrap();
        assert_eq!(sale.contracted, figure(0, 0, 0));
        assert_eq!(sale.to_move, figure(0, 0, 0));
        assert_eq!(product.open.purchase.unwrap().contracted, figure(0, 0, 0));
        assert!(product.has_closed);
        assert_eq!(product.closed.sale, None);
    }

    #[tokio::test]
    async fn has_closed_follows_every_filter_but_status() {
        let kit = Kit::new();
        let sold = sale_contract(&kit, 100, Pricing::Fixed(12_000));
        sale_contract(&kit, 50, Pricing::Fixed(12_000));
        close(&kit, &sold);

        let sale_only = ContractFilterInput {
            kind: Some("purchase".to_string()),
            status: Some("open".to_string()),
            ..input()
        };
        let none = totals(&kit, sale_only).await;
        let all = totals(&kit, status("open")).await;

        assert!(none.groups.is_empty());
        assert!(soybean(&all).has_closed);
    }

    #[tokio::test]
    async fn a_farm_sees_only_sale_and_no_situation() {
        let kit = Kit::new();
        example(&kit);

        let response = totals_for(&kit, CompanyKind::Farm, input()).await;

        assert_eq!(response.company_kind, CompanyKind::Farm);
        let product = soybean(&response);
        assert_eq!(product.open.purchase, None);
        assert_eq!(product.closed.purchase, None);
        assert_eq!(
            product.open.sale.unwrap().contracted,
            figure(4_500, 49_080_000, 400)
        );
        assert_eq!(product.closed.sale, Some(figure(0, 0, 0)));
        assert_eq!(product.situation, None);
        assert_eq!(
            product.situation_unavailable,
            Some(SituationUnavailable::Farm)
        );
    }

    #[tokio::test]
    async fn a_farm_asking_for_purchase_still_gets_only_sale() {
        let kit = Kit::new();
        example(&kit);
        let purchase_only = ContractFilterInput {
            kind: Some("purchase".to_string()),
            ..input()
        };

        let response = totals_for(&kit, CompanyKind::Farm, purchase_only).await;

        let product = soybean(&response);
        assert_eq!(product.open.purchase, None);
        assert!(product.open.sale.is_some());
    }

    #[tokio::test]
    async fn the_kind_filter_keeps_one_side_and_has_no_situation() {
        let kit = Kit::new();
        example(&kit);
        let purchases = ContractFilterInput {
            kind: Some("purchase".to_string()),
            ..input()
        };

        let response = totals(&kit, purchases).await;

        let product = soybean(&response);
        assert_eq!(product.open.sale, None);
        assert_eq!(product.closed.sale, None);
        assert_eq!(
            product.open.purchase.unwrap().contracted.quantity,
            sacks(3_500)
        );
        assert_eq!(product.situation, None);
        assert_eq!(
            product.situation_unavailable,
            Some(SituationUnavailable::KindFilter)
        );
    }

    #[tokio::test]
    async fn the_payment_modality_narrows_both_sides() {
        let kit = Kit::new();
        example(&kit);
        let on_fixation = ContractFilterInput {
            payment_modality: Some("on_fixation".to_string()),
            status: Some("open".to_string()),
            ..input()
        };

        let response = totals(&kit, on_fixation).await;

        let product = soybean(&response);
        assert_eq!(product.open.sale.unwrap().contracted.quantity, sacks(1_000));
        assert_eq!(
            product.open.purchase.unwrap().contracted.quantity,
            sacks(2_000)
        );
        assert!(product.situation.is_some());
    }

    #[tokio::test]
    async fn a_delivery_above_the_quantity_counts_zero_and_never_reduces_another() {
        let kit = Kit::new();
        let over = sale_contract(&kit, 100, Pricing::Fixed(12_000));
        sale_contract(&kit, 300, Pricing::Fixed(12_000));
        delivered_sale_at(&kit, &over, 130, 12_000);

        let response = totals(&kit, status("open")).await;

        let sale = soybean(&response).open.sale.unwrap();
        assert_eq!(sale.contracted.quantity, sacks(400));
        assert_eq!(sale.to_move.quantity, sacks(300));
    }

    #[tokio::test]
    async fn a_to_be_fixed_purchase_contract_has_nothing_priced_to_receive() {
        let kit = Kit::new();
        let buying = purchase_contract(&kit, 1_000, Pricing::ToBeFixed);
        delivered_purchase(&kit, &buying, 300, Some(10_000));

        let response = totals(&kit, input()).await;

        let purchase = soybean(&response).open.purchase.unwrap();
        assert_eq!(purchase.contracted, figure(1_000, 3_000_000, 700));
        assert_eq!(purchase.to_move, figure(700, 0, 700));
    }

    #[tokio::test]
    async fn the_fixed_part_still_to_deliver_ignores_grain_delivered_without_price() {
        let kit = Kit::new();
        let selling = sale_contract(&kit, 1_000, Pricing::ToBeFixed);
        let fixation = kit.fixation(&selling, 600, 11_800, "2026-03-01");
        let mut priced = kit.sale(kit.buyer, 500, "2026-03-12T12:00:00Z");
        priced.allocate_to_be_fixed(selling.id(), None).unwrap();
        priced
            .take_from_fixation(fixation.id(), 11_800, sacks(500))
            .unwrap();
        kit.store_sale(&priced);
        let mut waiting = kit.sale(kit.buyer, 100, "2026-03-13T12:00:00Z");
        waiting.allocate_to_be_fixed(selling.id(), None).unwrap();
        kit.store_sale(&waiting);

        let response = totals(&kit, input()).await;

        let sale = soybean(&response).open.sale.unwrap();
        assert_eq!(sale.contracted, figure(1_000, 7_080_000, 400));
        assert_eq!(sale.to_move, figure(400, 1_180_000, 300));
    }

    #[tokio::test]
    async fn the_value_still_to_deliver_equals_the_receiving_capacitys_contracts_to_deliver() {
        use crate::application::usecases::receiving_capacity::{
            ReceivingCapacityRequest, ReceivingCapacityUseCase,
        };

        let kit = Kit::new();
        let fixed = sale_contract(&kit, 2_000, Pricing::Fixed(12_000));
        delivered_sale_at(&kit, &fixed, 500, 12_000);
        let selling = sale_contract(&kit, 1_000, Pricing::ToBeFixed);
        let fixation = kit.fixation(&selling, 600, 11_800, "2026-03-01");
        let mut priced = kit.sale(kit.buyer, 500, "2026-03-12T12:00:00Z");
        priced.allocate_to_be_fixed(selling.id(), None).unwrap();
        priced
            .take_from_fixation(fixation.id(), 11_800, sacks(500))
            .unwrap();
        kit.store_sale(&priced);
        let mut waiting = kit.sale(kit.buyer, 100, "2026-03-13T12:00:00Z");
        waiting.allocate_to_be_fixed(selling.id(), None).unwrap();
        kit.store_sale(&waiting);

        let capacity = ReceivingCapacityUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["receiving_capacity:read"]),
                ReceivingCapacityRequest,
            )
            .await
            .unwrap()
            .data
            .contracts_to_deliver;
        let response = totals(&kit, status("open")).await;

        let sale = soybean(&response).open.sale.unwrap();
        assert_eq!(capacity, 19_180_000);
        assert_eq!(sale.to_move.value, Some(capacity));
    }

    #[tokio::test]
    async fn no_contract_gives_no_groups() {
        let kit = Kit::new();

        let response = totals(&kit, input()).await;

        assert!(response.groups.is_empty());
    }

    #[tokio::test]
    async fn safras_come_newest_first_and_each_product_has_its_own_block() {
        let kit = Kit::new();
        sale_contract(&kit, 100, Pricing::Fixed(12_000));
        other_product_contract(&kit, ContractKind::Sale, 200, 6_000);

        let response = totals(&kit, input()).await;

        let names: Vec<_> = response
            .groups
            .iter()
            .map(|group| group.harvest_name.as_str())
            .collect();
        assert_eq!(names, ["Milho 2026", "Soja 2025/26"]);
        assert_eq!(response.groups[0].products[0].product_name, "Milho");
        assert_eq!(
            response.groups[1].products[0]
                .open
                .sale
                .unwrap()
                .contracted
                .quantity,
            sacks(100)
        );
    }

    #[tokio::test]
    async fn without_contract_read_the_totals_are_refused() {
        let kit = Kit::new();

        let result = ContractsTotalsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["finance_report:read"]),
                ContractsTotalsRequest {
                    company_kind: CompanyKind::GrainMerchant,
                    filter: input(),
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
    }

    #[tokio::test]
    async fn the_owner_reads_without_the_permission_key() {
        let kit = Kit::new();

        let result = ContractsTotalsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ContractsTotalsRequest {
                    company_kind: CompanyKind::GrainMerchant,
                    filter: input(),
                },
            )
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn a_harvest_or_product_the_catalog_no_longer_returns_keeps_its_group_with_empty_names() {
        use std::sync::Arc;

        use crate::application::ports::fakes::harvest_catalog::FakeHarvestCatalog;
        use crate::application::ports::fakes::product_catalog::FakeProductCatalog;

        // Both inventory catalogs filter `deleted_at IS NULL`, so a soft-deleted harvest or
        // product still referenced by a live contract is missing from `find`; the contract
        // keeps counting and the names are empty (the contracts carry only ids).
        let kit = Kit::new();
        sale_contract(&kit, 100, Pricing::Fixed(12_000));
        let mut ports = kit.ports.clone();
        ports.harvests = Arc::new(FakeHarvestCatalog::default());
        ports.products = Arc::new(FakeProductCatalog::default());

        let response = ContractsTotalsUseCase::new(kit.repositories.clone(), ports)
            .handle(
                &kit.owner(),
                ContractsTotalsRequest {
                    company_kind: CompanyKind::GrainMerchant,
                    filter: input(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.groups.len(), 1);
        assert_eq!(response.groups[0].harvest_name, "");
        let product = soybean(&response);
        assert_eq!(product.product_name, "");
        assert_eq!(
            product.open.sale.unwrap().contracted,
            figure(100, 1_200_000, 0)
        );
    }

    #[tokio::test]
    async fn another_companys_harvest_product_or_partner_is_not_found() {
        let kit = Kit::new();
        for filter in [
            ContractFilterInput {
                harvest_id: Some(Uuid::now_v7()),
                ..input()
            },
            ContractFilterInput {
                product_id: Some(Uuid::now_v7()),
                ..input()
            },
            ContractFilterInput {
                partner_id: Some(Uuid::now_v7()),
                ..input()
            },
            ContractFilterInput {
                broker_id: Some(Uuid::now_v7()),
                ..input()
            },
        ] {
            let result = ContractsTotalsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    ContractsTotalsRequest {
                        company_kind: CompanyKind::GrainMerchant,
                        filter,
                    },
                )
                .await;

            assert!(matches!(result, Err(UseCaseError::NotFound(_))));
        }
    }

    #[tokio::test]
    async fn a_malformed_filter_and_the_removed_ones_are_invalid() {
        let kit = Kit::new();

        for refused in ["archived", "removed"] {
            let result = ContractsTotalsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    ContractsTotalsRequest {
                        company_kind: CompanyKind::GrainMerchant,
                        filter: status(refused),
                    },
                )
                .await;

            assert!(matches!(result, Err(UseCaseError::Domain(_))), "{refused}");
        }
    }

    // QA additions.

    #[tokio::test]
    async fn qa_unavailable_precedence_is_farm_then_closed_only_then_kind_filter() {
        let kit = Kit::new();
        example(&kit);
        let closed_sale = ContractFilterInput {
            kind: Some("sale".to_string()),
            status: Some("closed".to_string()),
            ..input()
        };
        let closed_purchase = || ContractFilterInput {
            kind: Some("purchase".to_string()),
            status: Some("closed".to_string()),
            ..input()
        };

        let farm = totals_for(&kit, CompanyKind::Farm, closed_purchase()).await;
        let merchant_sale = totals(&kit, closed_sale).await;
        let merchant_purchase = totals(&kit, closed_purchase()).await;

        assert_eq!(
            soybean(&farm).situation_unavailable,
            Some(SituationUnavailable::Farm)
        );
        assert_eq!(
            soybean(&merchant_sale).situation_unavailable,
            Some(SituationUnavailable::ClosedOnly)
        );
        let product = soybean(&merchant_purchase);
        assert_eq!(
            product.situation_unavailable,
            Some(SituationUnavailable::ClosedOnly)
        );
        assert_eq!(product.closed.sale, None);
        assert_eq!(product.closed.purchase, Some(figure(800, 9_120_000, 0)));
    }

    #[tokio::test]
    async fn qa_empty_status_equals_no_status_and_masking_is_null_not_zero() {
        let kit = Kit::new();
        example(&kit);

        let all = totals(&kit, status("")).await;
        let none = totals(&kit, input()).await;
        let open = totals(&kit, status("open")).await;

        assert_eq!(all, none);
        assert_eq!(soybean(&open).closed.sale, None);
        assert_ne!(soybean(&none).closed.sale, None);
    }

    #[tokio::test]
    async fn qa_a_situation_is_per_product_and_never_offsets_across_products() {
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        let kit = Kit::new();
        sale_contract(&kit, 100, Pricing::Fixed(12_000));
        other_product_contract(&kit, ContractKind::Purchase, 300, 6_000);

        let response = totals(&kit, input()).await;

        let products: Vec<_> = response.groups.iter().flat_map(|g| &g.products).collect();
        assert_eq!(products.len(), 2);
        for product in products {
            let situation = product.situation.unwrap();
            let expected = if product.product_name == "Soja" {
                Direction::SaleOver
            } else {
                Direction::PurchaseOver
            };
            assert_eq!(situation.contracted.direction, expected);
        }
    }
}

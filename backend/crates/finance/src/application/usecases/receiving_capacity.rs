use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::Utc;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::account_repository::AccountView;
use crate::application::repositories::traits::board_price_repository::BoardPriceFilter;
use crate::application::repositories::traits::contract_repository::ContractFilter;
use crate::application::repositories::traits::purchase_repository::PurchaseFilter;
use crate::application::repositories::traits::title_repository::TitleFilter;
use crate::application::usecases::settings::{Shareholder, shareholders};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::calendar;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::money::{GRAMS_PER_SACK, cents, round_div, value_of};
use crate::enterprise::value_objects::payment_terms::PaymentTerms;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOriginKind;

const PER_PAGE: u32 = 100;

pub struct ReceivingCapacityRequest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountBalance {
    pub account_id: Uuid,
    pub account_name: String,
    pub balance: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThirdPartyGrain {
    pub product_id: Uuid,
    pub product_name: Option<String>,
    pub quantity: i64,
    pub board_price_id: Option<Uuid>,
    pub price_per_sack: Option<i64>,
    pub value: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductCapacity {
    pub product_id: Uuid,
    pub product_name: Option<String>,
    pub price_per_sack: i64,
    pub quantity: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingBoardPrice {
    pub product_id: Uuid,
    pub product_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceClientGrain {
    pub partner_id: Uuid,
    pub partner_name: Option<String>,
    pub product_id: Uuid,
    pub product_name: Option<String>,
    pub quantity: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivingCapacity {
    pub accounts: Vec<AccountBalance>,
    pub cash: i64,
    /// `cash` = `cash_in_accounts` - `cash_on_cards`, both only for who has `account:read`.
    pub cash_in_accounts: Option<i64>,
    pub cash_on_cards: Option<i64>,
    /// What is left of the customers' credits: in `cash`, and theirs.
    pub customer_credits: i64,
    pub receivable_titles: i64,
    pub contracts_to_deliver: i64,
    pub receivable: i64,
    pub producer_payable_titles: i64,
    pub pending_purchases_value: Option<i64>,
    pub producer_payables: Option<i64>,
    pub shareholders: Vec<Shareholder>,
    pub service_clients: Vec<ServiceClientGrain>,
    pub third_party: Vec<ThirdPartyGrain>,
    pub capacity: Option<i64>,
    pub per_product: Option<Vec<ProductCapacity>>,
    pub no_cash: Option<bool>,
    pub missing_board_prices: Vec<MissingBoardPrice>,
    pub terms: Option<PaymentTerms>,
}

pub struct ReceivingCapacityResponse {
    pub data: ReceivingCapacity,
}

pub struct ReceivingCapacityUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn sum(values: impl Iterator<Item = i64>) -> Result<i64, UseCaseError> {
    Ok(cents(values.map(i128::from).sum())?)
}

impl ReceivingCapacityUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: ReceivingCapacityRequest,
    ) -> Result<ReceivingCapacityResponse, UseCaseError> {
        actor.require("receiving_capacity:read")?;
        let company_id = actor.company_id();
        let now = Utc::now();
        let today = calendar::today();

        let views = self.accounts(company_id).await?;
        let on_cards = sum(views
            .iter()
            .filter(|view| view.account.kind() == AccountKind::Card)
            .map(|view| (-view.balance).max(0)))?;
        let in_accounts = sum(views
            .iter()
            .filter(|view| !view.has_bills)
            .map(|view| match view.account.kind() {
                AccountKind::Card => view.balance.max(0),
                AccountKind::Bank | AccountKind::Cash => view.balance,
            }))?;
        let cash = sum([in_accounts, -on_cards].into_iter())?;
        let customer_credits = self
            .repositories
            .settlements
            .open_partner_credits(company_id)
            .await?;
        let reads_accounts = actor.has("account:read");
        let accounts = views
            .into_iter()
            .map(|view| AccountBalance {
                account_id: view.account.id(),
                account_name: view.account.name().to_string(),
                balance: view.balance,
            })
            .collect();
        let sale_titles = self
            .open_amount(company_id, TitleKind::Receivable, TitleOriginKind::Sale)
            .await?;
        let fixation_titles = self
            .open_amount(company_id, TitleKind::Receivable, TitleOriginKind::Fixation)
            .await?;
        let receivable_titles = sum([sale_titles, fixation_titles].into_iter())?;
        let contracts_to_deliver = self.contracts_to_deliver(company_id).await?;
        let receivable = sum([receivable_titles, contracts_to_deliver].into_iter())?;
        let producer_payable_titles = self
            .open_amount(company_id, TitleKind::Payable, TitleOriginKind::Purchase)
            .await?;

        let settings = self.repositories.settings.get(company_id).await?;
        let open_clients: HashSet<(Uuid, Uuid)> = self
            .repositories
            .service_contracts
            .open_client_products(company_id)
            .await?
            .into_iter()
            .collect();
        let mut third_party_grams: BTreeMap<Uuid, i64> = BTreeMap::new();
        let mut service_grams: BTreeMap<(Uuid, Uuid), i64> = BTreeMap::new();
        for balance in self.ports.stock.grain_balances(company_id, None).await? {
            if balance.quantity <= 0 || settings.is_house(balance.owner_id) {
                continue;
            }
            let grams = match balance
                .owner_id
                .filter(|&owner| open_clients.contains(&(owner, balance.product_id)))
            {
                Some(owner) => service_grams
                    .entry((owner, balance.product_id))
                    .or_default(),
                None => third_party_grams.entry(balance.product_id).or_default(),
            };
            *grams = sum([*grams, balance.quantity].into_iter())?;
        }
        let mut pending_grams: BTreeMap<Uuid, i64> = BTreeMap::new();
        for purchase in self.pending_purchases(company_id).await? {
            let grams = pending_grams.entry(purchase.0).or_default();
            *grams = sum([*grams, purchase.1].into_iter())?;
        }

        let board_prices = self.board_prices(company_id, now).await?;
        let mut product_ids: Vec<Uuid> = third_party_grams
            .keys()
            .chain(pending_grams.keys())
            .chain(board_prices.keys())
            .chain(service_grams.keys().map(|(_, product_id)| product_id))
            .copied()
            .collect();
        product_ids.sort();
        product_ids.dedup();
        let names: HashMap<Uuid, String> = if product_ids.is_empty() {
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
        let name = |product_id: &Uuid| names.get(product_id).cloned();

        let mut missing_board_prices = Vec::new();
        for product_id in &product_ids {
            if !board_prices.contains_key(product_id)
                && (third_party_grams.contains_key(product_id)
                    || pending_grams.contains_key(product_id))
            {
                missing_board_prices.push(MissingBoardPrice {
                    product_id: *product_id,
                    product_name: name(product_id),
                });
            }
        }

        let mut third_party = Vec::new();
        for (product_id, quantity) in &third_party_grams {
            let board_price = board_prices.get(product_id);
            third_party.push(ThirdPartyGrain {
                product_id: *product_id,
                product_name: name(product_id),
                quantity: *quantity,
                board_price_id: board_price.map(BoardPrice::id),
                price_per_sack: board_price.map(BoardPrice::price_per_sack),
                value: board_price
                    .map(|price| value_of(*quantity, price.price_per_sack()))
                    .transpose()?,
            });
        }

        let mut pending_values = Vec::new();
        for (product_id, quantity) in &pending_grams {
            if let Some(price) = board_prices.get(product_id) {
                pending_values.push(value_of(*quantity, price.price_per_sack())?);
            }
        }
        let pending_purchases_value = if pending_values.len() == pending_grams.len() {
            Some(sum(pending_values.into_iter())?)
        } else {
            None
        };
        let producer_payables = pending_purchases_value
            .map(|pending| sum([producer_payable_titles, pending].into_iter()))
            .transpose()?;

        let capacity = match (missing_board_prices.is_empty(), producer_payables) {
            (true, Some(payables)) => Some(cents(
                i128::from(cash) + i128::from(receivable)
                    - i128::from(customer_credits)
                    - i128::from(payables)
                    - third_party
                        .iter()
                        .filter_map(|grain| grain.value)
                        .map(i128::from)
                        .sum::<i128>(),
            )?),
            _ => None,
        };
        let per_product = capacity
            .map(|capacity| {
                board_prices
                    .values()
                    .map(|price| {
                        Ok(ProductCapacity {
                            product_id: price.product_id(),
                            product_name: name(&price.product_id()),
                            price_per_sack: price.price_per_sack(),
                            quantity: cents(round_div(
                                i128::from(capacity) * GRAMS_PER_SACK,
                                i128::from(price.price_per_sack()),
                            ))?,
                        })
                    })
                    .collect::<Result<Vec<_>, UseCaseError>>()
            })
            .transpose()?
            .map(|mut list| {
                list.sort_by(|a, b| {
                    (a.product_name.is_none(), &a.product_name, a.product_id).cmp(&(
                        b.product_name.is_none(),
                        &b.product_name,
                        b.product_id,
                    ))
                });
                list
            });
        let service_clients = self
            .service_clients(company_id, service_grams, &name)
            .await?;
        let terms = match (
            settings.buyer_payment_business_days(),
            settings.producer_payment_business_days(),
        ) {
            (Some(buyer), Some(producer)) => Some(PaymentTerms::new(today, buyer, producer)),
            _ => None,
        };

        Ok(ReceivingCapacityResponse {
            data: ReceivingCapacity {
                accounts,
                cash,
                cash_in_accounts: reads_accounts.then_some(in_accounts),
                cash_on_cards: reads_accounts.then_some(on_cards),
                customer_credits,
                receivable_titles,
                contracts_to_deliver,
                receivable,
                producer_payable_titles,
                pending_purchases_value,
                producer_payables,
                shareholders: shareholders(&self.ports, actor, &settings).await?,
                service_clients,
                third_party,
                no_cash: capacity.map(|capacity| capacity < 0),
                capacity,
                per_product,
                missing_board_prices,
                terms,
            },
        })
    }

    async fn service_clients(
        &self,
        company_id: Uuid,
        grams: BTreeMap<(Uuid, Uuid), i64>,
        product_name: &impl Fn(&Uuid) -> Option<String>,
    ) -> Result<Vec<ServiceClientGrain>, UseCaseError> {
        if grams.is_empty() {
            return Ok(Vec::new());
        }
        let mut partner_ids: Vec<Uuid> = grams.keys().map(|(partner_id, _)| *partner_id).collect();
        partner_ids.sort();
        partner_ids.dedup();
        let names = self.ports.partners.names(company_id, &partner_ids).await?;
        let mut list: Vec<ServiceClientGrain> = grams
            .into_iter()
            .map(|((partner_id, product_id), quantity)| ServiceClientGrain {
                partner_id,
                partner_name: names.get(&partner_id).cloned(),
                product_id,
                product_name: product_name(&product_id),
                quantity,
            })
            .collect();
        list.sort_by(|a, b| {
            (
                a.product_name.is_none(),
                &a.product_name,
                a.partner_name.is_none(),
                &a.partner_name,
                a.product_id,
                a.partner_id,
            )
                .cmp(&(
                    b.product_name.is_none(),
                    &b.product_name,
                    b.partner_name.is_none(),
                    &b.partner_name,
                    b.product_id,
                    b.partner_id,
                ))
        });
        Ok(list)
    }

    async fn accounts(&self, company_id: Uuid) -> Result<Vec<AccountView>, UseCaseError> {
        let mut all = Vec::new();
        for number in 1.. {
            let page = PageRequest::new(Some(number), Some(PER_PAGE))?;
            let found = self
                .repositories
                .accounts
                .list(company_id, None, &page)
                .await?;
            let last = found.items.is_empty();
            all.extend(found.items);
            if last || all.len() as i64 >= found.total {
                break;
            }
        }
        Ok(all)
    }

    async fn open_amount(
        &self,
        company_id: Uuid,
        kind: TitleKind,
        origin: TitleOriginKind,
    ) -> Result<i64, UseCaseError> {
        let filter = TitleFilter {
            kind: Some(kind),
            origin: Some(origin),
            ..TitleFilter::default()
        };
        let page = PageRequest::new(Some(1), Some(1))?;
        Ok(self
            .repositories
            .titles
            .list(company_id, &filter, calendar::today(), &page)
            .await?
            .open_amount)
    }

    async fn contracts_to_deliver(&self, company_id: Uuid) -> Result<i64, UseCaseError> {
        let filter = ContractFilter {
            kind: Some(ContractKind::Sale),
            open: Some(true),
            ..ContractFilter::default()
        };
        let mut contracts: Vec<Contract> = Vec::new();
        for number in 1.. {
            let page = PageRequest::new(Some(number), Some(PER_PAGE))?;
            let found = self
                .repositories
                .contracts
                .list(company_id, &filter, &page)
                .await?;
            let last = found.items.is_empty();
            contracts.extend(found.items);
            if last || contracts.len() as i64 >= found.total {
                break;
            }
        }
        let measured_ids: Vec<Uuid> = contracts
            .iter()
            .filter(|contract| contract.quantity().is_some() || contract.agreed_value().is_some())
            .map(Contract::id)
            .collect();
        let totals = if measured_ids.is_empty() {
            HashMap::new()
        } else {
            self.repositories
                .contracts
                .totals(company_id, &measured_ids)
                .await?
        };
        let mut values = Vec::new();
        let mut to_be_fixed = Vec::new();
        for contract in &contracts {
            let own = totals.get(&contract.id()).copied().unwrap_or_default();
            values.extend(contract.missing_value(own.delivered_value));
            match contract.pricing() {
                Pricing::Fixed(price) => {
                    if let Some(missing) = contract.missing(own.delivered) {
                        values.push(value_of(missing, price)?);
                    }
                }
                Pricing::ToBeFixed => to_be_fixed.push((
                    contract.missing(own.delivered),
                    self.repositories
                        .fixations
                        .of_contract(company_id, contract.id())
                        .await?,
                )),
                Pricing::BoardPrice => {}
            }
        }
        let ids: Vec<Uuid> = to_be_fixed
            .iter()
            .flat_map(|(_, fixations)| fixations.iter().map(|fixation| fixation.id()))
            .collect();
        if !ids.is_empty() {
            let used = self.repositories.fixations.used(company_id, &ids).await?;
            for (mut left, fixations) in to_be_fixed {
                for fixation in &fixations {
                    let mut free = (fixation.quantity()
                        - used.get(&fixation.id()).copied().unwrap_or(0))
                    .max(0);
                    if let Some(left) = &mut left {
                        free = free.min(*left);
                        *left -= free;
                    }
                    values.push(value_of(free, fixation.price_per_sack())?);
                }
            }
        }
        sum(values.into_iter())
    }

    async fn pending_purchases(&self, company_id: Uuid) -> Result<Vec<(Uuid, i64)>, UseCaseError> {
        let filter = PurchaseFilter {
            status: Some(CommercialStatus::Pending),
            ..PurchaseFilter::default()
        };
        let mut all = Vec::new();
        let mut seen = 0;
        for number in 1.. {
            let page = PageRequest::new(Some(number), Some(PER_PAGE))?;
            let found = self
                .repositories
                .purchases
                .list(company_id, &filter, &page)
                .await?;
            let last = found.items.is_empty();
            seen += found.items.len() as i64;
            all.extend(
                found
                    .items
                    .iter()
                    .map(|purchase| (purchase.product_id(), purchase.item().quantity())),
            );
            if last || seen >= found.total {
                break;
            }
        }
        Ok(all)
    }

    async fn board_prices(
        &self,
        company_id: Uuid,
        now: chrono::DateTime<Utc>,
    ) -> Result<HashMap<Uuid, BoardPrice>, UseCaseError> {
        let filter = BoardPriceFilter {
            in_effect_at: Some(now),
            ..BoardPriceFilter::default()
        };
        let mut found_all: HashMap<Uuid, BoardPrice> = HashMap::new();
        let mut seen = 0;
        for number in 1.. {
            let page = PageRequest::new(Some(number), Some(PER_PAGE))?;
            let found = self
                .repositories
                .board_prices
                .list(company_id, &filter, &page)
                .await?;
            let last = found.items.is_empty();
            seen += found.items.len() as i64;
            for price in found.items {
                found_all.entry(price.product_id()).or_insert(price);
            }
            if last || seen >= found.total {
                break;
            }
        }
        Ok(found_all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::contracts_totals::testing::{by_value, delivered_sale_at};
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
    use crate::application::usecases::service_contract::fixtures::{
        registered, registered_with, request,
    };
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
    use crate::enterprise::entities::service_contract::ServiceContract;
    use crate::enterprise::entities::settings::Settings;
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::contract_number::ContractNumber;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    #[test]
    fn sum_of_near_max_values_is_an_error_not_a_panic() {
        assert_eq!(sum([i64::MAX - 1, 1].into_iter()).unwrap(), i64::MAX);
        assert!(sum([i64::MAX, i64::MAX].into_iter()).is_err());
    }

    struct Example {
        receivable: Title,
        magno: Uuid,
        clovito: Uuid,
        pedro: Uuid,
    }

    fn title(kit: &Kit, kind: TitleKind, origin: TitleOrigin, amount: i64) -> Title {
        let (partner_id, category) = match kind {
            TitleKind::Payable => (kit.producer, kit.expense()),
            TitleKind::Receivable => (kit.buyer, kit.income()),
        };
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind,
            partner_id: Some(partner_id),
            description: "Título",
            category_id: category.id(),
            origin,
            installments: vec![InstallmentDraft {
                due_on: date("2026-01-10"),
                amount,
            }],
        })
        .unwrap();
        kit.store_title(&title);
        title
    }

    fn shareholders(kit: &Kit, ids: Vec<Uuid>) {
        let mut settings = Settings::defaults(kit.company_id);
        settings.set_shareholders(ids);
        kit.store.seed(|state| {
            state.settings.clear();
            state.settings.push(settings);
        });
    }

    fn balance(
        kit: &Kit,
        product_id: Uuid,
        owner: Option<Uuid>,
        harvest: Option<Uuid>,
        count: i64,
    ) {
        kit.stock
            .set(kit.company_id, product_id, owner, harvest, sacks(count));
    }

    fn pending_purchase(kit: &Kit, product_id: Uuid, count: i64) -> Purchase {
        let purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id,
            quantity: sacks(count),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        purchase
    }

    fn example(kit: &Kit) -> Example {
        kit.bank_account("Banco do Brasil", 35_000_000);
        kit.bank_account("Sicredi", 15_000_000);
        let receivable = title(
            kit,
            TitleKind::Receivable,
            TitleOrigin::Sale(Uuid::now_v7()),
            10_000_000,
        );
        let receivable = kit.pay(&receivable, 4_000_000);
        let v1 = kit.contract(
            ContractKind::Sale,
            3_500,
            Pricing::Fixed(12_100),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let mut delivered = kit.sale(kit.buyer, 1_500, "2026-03-12T12:00:00Z");
        delivered
            .price_by_fixed_contract(v1.id(), 12_100, None)
            .unwrap();
        kit.store_sale(&delivered);
        let (magno, clovito, pedro) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        kit.partners.set(kit.company_id, magno, "Magno");
        kit.partners.set(kit.company_id, clovito, "Clovito");
        kit.partners.set(kit.company_id, pedro, "Pedro");
        let harvest = Some(kit.harvest.id);
        balance(kit, kit.soybean.id, Some(kit.producer), harvest, 800);
        balance(kit, kit.soybean.id, Some(pedro), harvest, 1_200);
        balance(kit, kit.soybean.id, Some(magno), harvest, 18_430);
        balance(kit, kit.soybean.id, Some(clovito), harvest, 13_275);
        balance(kit, kit.soybean.id, None, harvest, 1_000);
        kit.board_price(kit.soybean.id, "2026-01-01T12:00:00Z", 12_000);
        shareholders(kit, vec![magno, clovito]);
        Example {
            receivable,
            magno,
            clovito,
            pedro,
        }
    }

    async fn capacity(kit: &Kit) -> ReceivingCapacity {
        ReceivingCapacityUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["receiving_capacity:read"]),
                ReceivingCapacityRequest,
            )
            .await
            .unwrap()
            .data
    }

    #[tokio::test]
    async fn the_example_shows_each_part_and_what_can_still_be_received() {
        let kit = Kit::new();
        let example = example(&kit);

        let figures = capacity(&kit).await;

        let mut accounts: Vec<_> = figures
            .accounts
            .iter()
            .map(|account| (account.account_name.as_str(), account.balance))
            .collect();
        accounts.sort();
        assert_eq!(
            accounts,
            [("Banco do Brasil", 35_000_000), ("Sicredi", 15_000_000)]
        );
        assert_eq!(figures.cash, 50_000_000);
        assert_eq!(figures.receivable_titles, 6_000_000);
        assert_eq!(figures.contracts_to_deliver, 24_200_000);
        assert_eq!(figures.receivable, 30_200_000);
        assert_eq!(figures.producer_payables, Some(0));
        assert_eq!(
            figures.third_party,
            [ThirdPartyGrain {
                product_id: kit.soybean.id,
                product_name: Some("Soja".to_string()),
                quantity: sacks(2_000),
                board_price_id: figures.third_party[0].board_price_id,
                price_per_sack: Some(12_000),
                value: Some(24_000_000),
            }]
        );
        assert_eq!(figures.capacity, Some(56_200_000));
        assert_eq!(
            figures.per_product,
            Some(vec![ProductCapacity {
                product_id: kit.soybean.id,
                product_name: Some("Soja".to_string()),
                price_per_sack: 12_000,
                quantity: 281_000_000,
            }])
        );
        assert_eq!(figures.no_cash, Some(false));
        assert!(figures.missing_board_prices.is_empty());
        let names: Vec<_> = figures
            .shareholders
            .iter()
            .map(|shareholder| shareholder.partner_id)
            .collect();
        assert_eq!(names, [example.clovito, example.magno]);
        assert_eq!(figures.terms, None);
    }

    #[tokio::test]
    async fn a_partner_taken_off_the_shareholders_counts_as_a_third_party() {
        let kit = Kit::new();
        let example = example(&kit);
        shareholders(&kit, vec![example.magno]);

        let figures = capacity(&kit).await;

        assert_eq!(figures.third_party[0].quantity, sacks(15_275));
        assert_eq!(figures.capacity, Some(56_200_000 - 159_300_000));
        assert_eq!(figures.no_cash, Some(true));
    }

    #[tokio::test]
    async fn settling_a_receivable_or_delivering_a_contract_doesnt_change_the_capacity() {
        let kit = Kit::new();
        let example = example(&kit);
        let before = capacity(&kit).await.capacity;

        kit.pay(&example.receivable, 2_000_000);
        kit.store.seed(|state| {
            let sicredi = state
                .accounts
                .iter()
                .find(|account| account.name() == "Sicredi")
                .unwrap()
                .clone();
            let mut account = sicredi.clone();
            account
                .reshape(
                    crate::enterprise::value_objects::account_kind::AccountKind::Bank,
                    sicredi.bank().cloned(),
                    17_000_000,
                    sicredi.opening_on(),
                )
                .unwrap();
            state.accounts.retain(|stored| stored.id() != sicredi.id());
            state.accounts.push(account);
        });
        let settled = capacity(&kit).await;

        assert_eq!(settled.receivable_titles, 4_000_000);
        assert_eq!(settled.cash, 52_000_000);
        assert_eq!(settled.capacity, before);
    }

    #[tokio::test]
    async fn the_a_receber_counts_fixations_not_delivered_and_leaves_out_the_rest() {
        let kit = Kit::new();
        let to_fix = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.fixation(&to_fix, 500, 12_500, "2026-03-01");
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
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        removed.remove();
        kit.store.seed(|state| {
            state
                .contracts
                .retain(|stored| stored.id() != closed.id() && stored.id() != removed.id());
            state.contracts.push(closed.clone());
            state.contracts.push(removed.clone());
        });
        kit.contract(
            ContractKind::Purchase,
            1_000,
            Pricing::Fixed(11_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        title(
            &kit,
            TitleKind::Receivable,
            TitleOrigin::Fixation(Uuid::now_v7()),
            300_000,
        );
        kit.manual_title(TitleKind::Receivable, "2026-01-10", 999_999);
        title(
            &kit,
            TitleKind::Receivable,
            TitleOrigin::Withdrawal(Uuid::now_v7()),
            888_888,
        );

        let figures = capacity(&kit).await;

        assert_eq!(figures.contracts_to_deliver, 6_250_000);
        assert_eq!(figures.receivable_titles, 300_000);
        assert_eq!(figures.receivable, 6_550_000);
    }

    #[tokio::test]
    async fn a_sale_contract_by_value_adds_what_its_priced_loads_leave_of_the_value() {
        let kit = Kit::new();
        let fixed = by_value(&kit, ContractKind::Sale, 10_000_000);
        delivered_sale_at(&kit, &fixed, 100, 12_000);
        let over = by_value(&kit, ContractKind::Sale, 1_000_000);
        delivered_sale_at(&kit, &over, 100, 12_000);
        by_value(&kit, ContractKind::Purchase, 20_000_000);
        let at_the_lousa = by_value(&kit, ContractKind::Sale, 5_000_000).at_board_price(0);
        kit.store.seed(|state| {
            state
                .contracts
                .retain(|stored| stored.id() != at_the_lousa.id());
            state.contracts.push(at_the_lousa.clone());
        });
        let mut waiting = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        waiting
            .allocate_to_be_fixed(at_the_lousa.id(), None)
            .unwrap();
        kit.store_sale(&waiting);

        assert_eq!(capacity(&kit).await.contracts_to_deliver, 13_800_000);

        let lousa = kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        waiting
            .price_by_lousa_contract(at_the_lousa.id(), lousa.id(), 12_000, None)
            .unwrap();
        kit.store_sale(&waiting);

        assert_eq!(capacity(&kit).await.contracts_to_deliver, 12_600_000);
    }

    #[tokio::test]
    async fn a_fixation_above_the_contract_counts_nothing_once_the_extra_load_is_undone() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        kit.fixation(&contract, 1_000, 6_000, "2026-03-01");
        kit.fixation(&contract, 50, 7_000, "2026-03-02");
        let link = async |sale: Uuid| {
            UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateSaleRequest {
                        id: sale,
                        buyer_id: None,
                        price_per_sack: None,
                        contract_id: Some(contract.id()),
                        due_on: None,
                        version: None,
                        confirm_end_allocations: None,
                        confirm_over_contract: Some(true),
                    },
                )
                .await
                .unwrap();
        };
        link(kit.sale(kit.buyer, 400, "2026-03-05T15:00:00Z").id()).await;
        assert_eq!(capacity(&kit).await.contracts_to_deliver, 600 * 6_000);

        link(kit.sale(kit.buyer, 600, "2026-03-06T15:00:00Z").id()).await;
        let extra = kit.sale(kit.buyer, 50, "2026-03-07T15:00:00Z").id();
        link(extra).await;
        kit.store
            .seed(|state| state.sales.retain(|sale| sale.id() != extra));

        assert_eq!(capacity(&kit).await.contracts_to_deliver, 0);
    }

    #[tokio::test]
    async fn the_receivables_of_sale_allocations_count_as_a_receber() {
        let kit = Kit::new();
        title(
            &kit,
            TitleKind::Receivable,
            TitleOrigin::Sale(Uuid::now_v7()),
            100_000,
        );
        title(
            &kit,
            TitleKind::Receivable,
            TitleOrigin::SaleAllocation(Uuid::now_v7()),
            250_000,
        );

        let figures = capacity(&kit).await;

        assert_eq!(figures.receivable_titles, 350_000);
    }

    #[tokio::test]
    async fn a_negative_capacity_raises_the_alarm_and_zero_doesnt() {
        let kit = Kit::new();
        let account = kit.bank_account("Banco do Brasil", 10_000_000);
        balance(
            &kit,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            2_000,
        );
        kit.board_price(kit.soybean.id, "2026-01-01T12:00:00Z", 12_000);

        let negative = capacity(&kit).await;
        kit.store.seed(|state| {
            let mut richer = account.clone();
            richer
                .reshape(
                    crate::enterprise::value_objects::account_kind::AccountKind::Bank,
                    account.bank().cloned(),
                    24_000_000,
                    account.opening_on(),
                )
                .unwrap();
            state.accounts.clear();
            state.accounts.push(richer);
        });
        let zero = capacity(&kit).await;

        assert_eq!(negative.capacity, Some(-14_000_000));
        assert_eq!(negative.per_product.unwrap()[0].quantity, -70_000_000);
        assert_eq!(negative.no_cash, Some(true));
        assert_eq!(zero.capacity, Some(0));
        assert_eq!(zero.no_cash, Some(false));
    }

    #[tokio::test]
    async fn a_purchase_moves_the_grain_into_the_payables_and_an_unpriced_one_counts_at_the_lousa()
    {
        let kit = Kit::new();
        example(&kit);
        balance(
            &kit,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            400,
        );
        title(
            &kit,
            TitleKind::Payable,
            TitleOrigin::Purchase(Uuid::now_v7()),
            5_000_000,
        );

        let sold = capacity(&kit).await;
        pending_purchase(&kit, kit.soybean.id, 100);
        let unpriced = capacity(&kit).await;

        assert_eq!(sold.third_party[0].quantity, sacks(1_600));
        assert_eq!(sold.third_party[0].value, Some(19_200_000));
        assert_eq!(sold.producer_payable_titles, 5_000_000);
        assert_eq!(sold.producer_payables, Some(5_000_000));
        assert_eq!(sold.capacity, Some(56_000_000));
        assert_eq!(unpriced.pending_purchases_value, Some(1_200_000));
        assert_eq!(unpriced.producer_payables, Some(6_200_000));
    }

    #[tokio::test]
    async fn several_grains_make_one_capacity_shown_per_product_at_its_lousa() {
        let kit = Kit::new();
        kit.bank_account("Banco do Brasil", 50_000_000);
        title(
            &kit,
            TitleKind::Receivable,
            TitleOrigin::Sale(Uuid::now_v7()),
            4_000_000,
        );
        balance(
            &kit,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            2_000,
        );
        balance(
            &kit,
            kit.corn.id,
            Some(kit.producer),
            Some(kit.corn_harvest.id),
            3_000,
        );
        kit.board_price(kit.soybean.id, "2026-01-01T12:00:00Z", 12_000);
        kit.board_price(kit.corn.id, "2026-01-01T12:00:00Z", 6_000);

        let figures = capacity(&kit).await;

        assert_eq!(figures.capacity, Some(12_000_000));
        let per_product: Vec<_> = figures
            .per_product
            .unwrap()
            .into_iter()
            .map(|product| (product.product_name.unwrap(), product.quantity))
            .collect();
        assert_eq!(
            per_product,
            [
                ("Milho".to_string(), sacks(2_000)),
                ("Soja".to_string(), sacks(1_000))
            ]
        );
    }

    #[tokio::test]
    async fn a_product_without_a_lousa_stops_the_figure_but_not_the_parts() {
        let kit = Kit::new();
        example(&kit);
        balance(
            &kit,
            kit.corn.id,
            Some(kit.producer),
            Some(kit.corn_harvest.id),
            3_000,
        );
        pending_purchase(&kit, kit.corn.id, 10);

        let figures = capacity(&kit).await;

        assert_eq!(
            figures.missing_board_prices,
            [MissingBoardPrice {
                product_id: kit.corn.id,
                product_name: Some("Milho".to_string()),
            }]
        );
        let corn = figures
            .third_party
            .iter()
            .find(|grain| grain.product_id == kit.corn.id)
            .unwrap();
        assert_eq!(corn.quantity, sacks(3_000));
        assert_eq!(
            (corn.board_price_id, corn.price_per_sack, corn.value),
            (None, None, None)
        );
        assert_eq!(figures.capacity, None);
        assert_eq!(figures.per_product, None);
        assert_eq!(figures.no_cash, None);
        assert_eq!(figures.pending_purchases_value, None);
        assert_eq!(figures.producer_payables, None);
        assert_eq!(figures.cash, 50_000_000);
        assert_eq!(figures.receivable, 30_200_000);
        assert_eq!(figures.producer_payable_titles, 0);
        assert_eq!(figures.shareholders.len(), 2);
        let soybean = figures
            .third_party
            .iter()
            .find(|grain| grain.product_id == kit.soybean.id)
            .unwrap();
        assert_eq!(soybean.value, Some(24_000_000));
    }

    #[tokio::test]
    async fn third_party_grain_of_every_harvest_and_sem_safra_counts_summed_then_valued_once() {
        let kit = Kit::new();
        let producer = Some(kit.producer);
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            producer,
            Some(kit.old_harvest.id),
            1,
        );
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            producer,
            Some(kit.harvest.id),
            1,
        );
        kit.stock
            .set(kit.company_id, kit.soybean.id, producer, None, 1);
        kit.board_price(kit.soybean.id, "2026-01-01T12:00:00Z", 10_000);

        let figures = capacity(&kit).await;

        assert_eq!(figures.third_party[0].quantity, 3);
        assert_eq!(figures.third_party[0].value, Some(1));
    }

    #[tokio::test]
    async fn the_terms_come_once_both_are_set() {
        let kit = Kit::new();
        let mut settings = Settings::defaults(kit.company_id);
        settings.set_buyer_payment_days(Some(2)).unwrap();
        kit.store
            .seed(|state| state.settings.push(settings.clone()));
        assert_eq!(capacity(&kit).await.terms, None);

        settings.set_producer_payment_days(Some(3)).unwrap();
        kit.store.seed(|state| {
            state.settings.clear();
            state.settings.push(settings);
        });
        let terms = capacity(&kit).await.terms.unwrap();

        assert_eq!((terms.buyer_days, terms.producer_days), (2, 3));
        assert_eq!((terms.slack_days, terms.risk), (1, false));
        assert_eq!(
            terms.buyer_pays_on,
            crate::enterprise::value_objects::payment_terms::add_business_days(
                calendar::today(),
                2
            )
        );
    }

    #[tokio::test]
    async fn needs_the_permission_the_owner_always_sees_it_and_it_writes_nothing() {
        let kit = Kit::new();
        example(&kit);
        let usecase = ReceivingCapacityUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["finance_report:read"]),
                    ReceivingCapacityRequest
                )
                .await,
            Err(UseCaseError::Forbidden("receiving_capacity:read"))
        ));
        assert!(
            usecase
                .handle(&kit.owner(), ReceivingCapacityRequest)
                .await
                .is_ok()
        );
        assert_eq!(kit.store.commits(), 0);
        assert!(kit.store.actions().is_empty());
    }

    fn replace(kit: &Kit, contract: &ServiceContract) {
        kit.store.seed(|state| {
            state
                .service_contracts
                .retain(|stored| stored.id() != contract.id());
            state.service_contracts.push(contract.clone());
        });
    }

    async fn service_contract(kit: &Kit, partner_id: Uuid, product_id: Uuid) -> ServiceContract {
        let harvest_id = if product_id == kit.corn.id {
            kit.corn_harvest.id
        } else {
            kit.harvest.id
        };
        registered_with(
            kit,
            crate::application::usecases::service_contract::register::RegisterServiceContractRequest {
                partner_id,
                product_id,
                harvest_id,
                ..request(kit)
            },
        )
        .await
    }

    fn soybean_of(figures: &ReceivingCapacity, kit: &Kit) -> Option<ThirdPartyGrain> {
        figures
            .third_party
            .iter()
            .find(|grain| grain.product_id == kit.soybean.id)
            .cloned()
    }

    fn client(
        kit: &Kit,
        partner_id: Uuid,
        name: &str,
        product: &str,
        count: i64,
    ) -> ServiceClientGrain {
        let product_id = if product == "Milho" {
            kit.corn.id
        } else {
            kit.soybean.id
        };
        ServiceClientGrain {
            partner_id,
            partner_name: Some(name.to_string()),
            product_id,
            product_name: Some(product.to_string()),
            quantity: sacks(count),
        }
    }

    #[tokio::test]
    async fn a_service_clients_grain_of_that_product_leaves_third_party_and_his_other_products_count()
     {
        let kit = Kit::new();
        kit.bank_account("Banco do Brasil", 50_000_000);
        let producer = Some(kit.producer);
        balance(
            &kit,
            kit.soybean.id,
            producer,
            Some(kit.old_harvest.id),
            100,
        );
        balance(&kit, kit.soybean.id, producer, Some(kit.harvest.id), 200);
        balance(&kit, kit.soybean.id, producer, None, 300);
        balance(
            &kit,
            kit.soybean.id,
            Some(Uuid::now_v7()),
            Some(kit.harvest.id),
            400,
        );
        balance(
            &kit,
            kit.corn.id,
            producer,
            Some(kit.corn_harvest.id),
            1_000,
        );
        kit.board_price(kit.soybean.id, "2026-01-01T12:00:00Z", 12_000);
        kit.board_price(kit.corn.id, "2026-01-01T12:00:00Z", 6_000);
        let before = capacity(&kit).await;

        registered(&kit).await;
        let after = capacity(&kit).await;

        assert_eq!(soybean_of(&before, &kit).unwrap().quantity, sacks(1_000));
        assert_eq!(soybean_of(&after, &kit).unwrap().quantity, sacks(400));
        let corn = after
            .third_party
            .iter()
            .find(|grain| grain.product_id == kit.corn.id)
            .unwrap();
        assert_eq!(corn.quantity, sacks(1_000));
        assert_eq!(
            after.capacity.unwrap() - before.capacity.unwrap(),
            7_200_000
        );
        assert_eq!(
            after.service_clients,
            [client(&kit, kit.producer, "João da Silva", "Soja", 600)]
        );
        assert!(before.service_clients.is_empty());
    }

    #[tokio::test]
    async fn a_closed_or_removed_contract_counts_the_grain_again_and_a_reopened_one_leaves_it_out()
    {
        let kit = Kit::new();
        balance(
            &kit,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            800,
        );
        kit.board_price(kit.soybean.id, "2026-01-01T12:00:00Z", 12_000);
        let mut contract = registered(&kit).await;
        let open = capacity(&kit).await;

        contract.close();
        replace(&kit, &contract);
        let closed = capacity(&kit).await;
        contract.reopen().unwrap();
        replace(&kit, &contract);
        let reopened = capacity(&kit).await;
        contract.remove();
        replace(&kit, &contract);
        let removed = capacity(&kit).await;

        assert_eq!(soybean_of(&open, &kit), None);
        assert_eq!(open.capacity, Some(0));
        assert_eq!(soybean_of(&closed, &kit).unwrap().quantity, sacks(800));
        assert_eq!(closed.capacity, Some(-9_600_000));
        assert!(closed.service_clients.is_empty());
        assert_eq!(reopened, open);
        assert_eq!(removed, closed);
    }

    #[tokio::test]
    async fn another_companys_open_contract_partner_and_balance_add_nothing() {
        let kit = Kit::new();
        balance(
            &kit,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            800,
        );
        kit.board_price(kit.soybean.id, "2026-01-01T12:00:00Z", 12_000);
        let own = registered(&kit).await;
        let other_company = Uuid::now_v7();
        let foreign = ServiceContract::new(
            other_company,
            ContractNumber::new("040/2026").unwrap(),
            own.terms(),
        )
        .unwrap();
        kit.store.seed(|state| {
            state
                .service_contracts
                .retain(|stored| stored.id() != own.id());
            state.service_contracts.push(foreign);
        });
        kit.partners.set(other_company, kit.producer, "Outro nome");
        kit.stock.set(
            other_company,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            sacks(5_000),
        );

        let figures = capacity(&kit).await;

        assert_eq!(soybean_of(&figures, &kit).unwrap().quantity, sacks(800));
        assert_eq!(figures.capacity, Some(-9_600_000));
        assert!(figures.service_clients.is_empty());
    }

    #[tokio::test]
    async fn a_service_client_is_named_only_from_the_actors_company() {
        let kit = Kit::new();
        let client_id = Uuid::now_v7();
        kit.partners.set(Uuid::now_v7(), client_id, "Outra empresa");
        balance(
            &kit,
            kit.soybean.id,
            Some(client_id),
            Some(kit.harvest.id),
            10,
        );
        kit.board_price(kit.soybean.id, "2026-01-01T12:00:00Z", 12_000);
        kit.partners.set(kit.company_id, client_id, "Prado Cereais");
        service_contract(&kit, client_id, kit.soybean.id).await;
        kit.partners.remove(kit.company_id, client_id);

        let figures = capacity(&kit).await;

        assert_eq!(figures.service_clients.len(), 1);
        assert_eq!(figures.service_clients[0].partner_name, None);
    }

    #[tokio::test]
    async fn a_product_whose_only_third_party_grain_is_a_service_clients_needs_no_lousa() {
        let kit = Kit::new();
        kit.bank_account("Banco do Brasil", 10_000_000);
        balance(
            &kit,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            800,
        );
        registered(&kit).await;

        let figures = capacity(&kit).await;

        assert!(figures.missing_board_prices.is_empty());
        assert!(figures.third_party.is_empty());
        assert_eq!(figures.capacity, Some(10_000_000));
        assert_eq!(
            figures.service_clients,
            [client(&kit, kit.producer, "João da Silva", "Soja", 800)]
        );
    }

    #[tokio::test]
    async fn a_pending_purchase_keeps_a_service_clients_product_without_a_lousa_missing() {
        let kit = Kit::new();
        kit.bank_account("Banco do Brasil", 10_000_000);
        balance(
            &kit,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            800,
        );
        registered(&kit).await;
        pending_purchase(&kit, kit.soybean.id, 100);

        let figures = capacity(&kit).await;

        assert_eq!(
            figures.missing_board_prices,
            [MissingBoardPrice {
                product_id: kit.soybean.id,
                product_name: Some("Soja".to_string()),
            }]
        );
        assert_eq!(figures.capacity, None);
        assert!(figures.third_party.is_empty());
        assert_eq!(figures.service_clients.len(), 1);
    }

    #[tokio::test]
    async fn the_example_with_joao_as_a_service_client_of_soja_leaves_his_800_sc_out() {
        let kit = Kit::new();
        example(&kit);
        let mut contract = registered(&kit).await;

        let open = capacity(&kit).await;
        let mut closed_contract = contract.clone();
        closed_contract.close();
        replace(&kit, &closed_contract);
        let closed = capacity(&kit).await;
        contract.remove();
        replace(&kit, &contract);
        let removed = capacity(&kit).await;

        let soybean = soybean_of(&open, &kit).unwrap();
        assert_eq!(soybean.quantity, sacks(1_200));
        assert_eq!(soybean.value, Some(14_400_000));
        assert_eq!(open.capacity, Some(65_800_000));
        assert_eq!(
            open.service_clients,
            [client(&kit, kit.producer, "João da Silva", "Soja", 800)]
        );
        for counted in [closed, removed] {
            assert_eq!(soybean_of(&counted, &kit).unwrap().quantity, sacks(2_000));
            assert_eq!(counted.capacity, Some(56_200_000));
            assert!(counted.service_clients.is_empty());
        }
    }

    #[tokio::test]
    async fn the_example_with_pedro_as_a_service_client_of_soja_leaves_his_1200_sc_out() {
        let kit = Kit::new();
        let example = example(&kit);
        service_contract(&kit, example.pedro, kit.soybean.id).await;

        let figures = capacity(&kit).await;

        let soybean = soybean_of(&figures, &kit).unwrap();
        assert_eq!(soybean.quantity, sacks(800));
        assert_eq!(soybean.value, Some(9_600_000));
        assert_eq!(figures.capacity, Some(70_600_000));
        assert_eq!(
            figures.service_clients,
            [client(&kit, example.pedro, "Pedro", "Soja", 1_200)]
        );
    }

    #[tokio::test]
    async fn a_shareholder_who_is_also_a_service_client_is_left_out_once() {
        let kit = Kit::new();
        let example = example(&kit);
        service_contract(&kit, example.magno, kit.soybean.id).await;

        let figures = capacity(&kit).await;

        assert_eq!(soybean_of(&figures, &kit).unwrap().quantity, sacks(2_000));
        assert_eq!(figures.capacity, Some(56_200_000));
        assert!(figures.service_clients.is_empty());
        assert_eq!(figures.shareholders.len(), 2);
    }

    #[tokio::test]
    async fn the_service_clients_are_listed_by_product_then_client_with_a_balance_only() {
        let kit = Kit::new();
        let (ana, bruno, carla) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        kit.partners.set(kit.company_id, ana, "Ana");
        kit.partners.set(kit.company_id, bruno, "Bruno");
        kit.partners.set(kit.company_id, carla, "Carla");
        balance(&kit, kit.soybean.id, Some(bruno), Some(kit.harvest.id), 30);
        balance(&kit, kit.soybean.id, Some(ana), Some(kit.harvest.id), 10);
        balance(&kit, kit.soybean.id, Some(ana), None, 5);
        balance(&kit, kit.corn.id, Some(ana), Some(kit.corn_harvest.id), 20);
        balance(&kit, kit.soybean.id, Some(carla), Some(kit.harvest.id), 40);
        balance(
            &kit,
            kit.corn.id,
            Some(kit.producer),
            Some(kit.corn_harvest.id),
            0,
        );
        service_contract(&kit, bruno, kit.soybean.id).await;
        service_contract(&kit, ana, kit.soybean.id).await;
        service_contract(&kit, ana, kit.corn.id).await;
        service_contract(&kit, kit.producer, kit.corn.id).await;
        let mut closed = service_contract(&kit, carla, kit.soybean.id).await;
        closed.close();
        replace(&kit, &closed);

        let figures = capacity(&kit).await;

        assert_eq!(
            figures.service_clients,
            [
                client(&kit, ana, "Ana", "Milho", 20),
                client(&kit, ana, "Ana", "Soja", 15),
                client(&kit, bruno, "Bruno", "Soja", 30),
            ]
        );
        assert_eq!(soybean_of(&figures, &kit).unwrap().quantity, sacks(40));
    }

    #[tokio::test]
    async fn without_an_open_service_contract_the_service_clients_are_empty() {
        let kit = Kit::new();
        example(&kit);

        assert!(capacity(&kit).await.service_clients.is_empty());
    }

    #[tokio::test]
    async fn two_open_contracts_of_the_same_client_and_product_list_the_grain_once() {
        let kit = Kit::new();
        balance(
            &kit,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            800,
        );
        kit.board_price(kit.soybean.id, "2026-01-01T12:00:00Z", 12_000);
        service_contract(&kit, kit.producer, kit.soybean.id).await;
        service_contract(&kit, kit.producer, kit.soybean.id).await;

        let figures = capacity(&kit).await;

        assert_eq!(
            figures.service_clients,
            [client(&kit, kit.producer, "João da Silva", "Soja", 800)]
        );
        assert_eq!(soybean_of(&figures, &kit), None);
    }

    #[tokio::test]
    async fn a_service_clients_negative_balance_is_not_summed_into_the_list() {
        let kit = Kit::new();
        let producer = Some(kit.producer);
        balance(&kit, kit.soybean.id, producer, Some(kit.harvest.id), 800);
        balance(&kit, kit.soybean.id, producer, None, -300);
        kit.board_price(kit.soybean.id, "2026-01-01T12:00:00Z", 12_000);
        service_contract(&kit, kit.producer, kit.soybean.id).await;

        let figures = capacity(&kit).await;

        assert_eq!(
            figures.service_clients,
            [client(&kit, kit.producer, "João da Silva", "Soja", 800)]
        );
    }

    #[tokio::test]
    async fn a_service_clients_other_product_without_a_lousa_is_still_missing() {
        let kit = Kit::new();
        let producer = Some(kit.producer);
        balance(&kit, kit.soybean.id, producer, Some(kit.harvest.id), 800);
        balance(&kit, kit.corn.id, producer, Some(kit.corn_harvest.id), 500);
        kit.board_price(kit.soybean.id, "2026-01-01T12:00:00Z", 12_000);
        service_contract(&kit, kit.producer, kit.soybean.id).await;

        let figures = capacity(&kit).await;

        assert_eq!(
            figures.missing_board_prices,
            [MissingBoardPrice {
                product_id: kit.corn.id,
                product_name: Some("Milho".to_string()),
            }]
        );
        assert_eq!(figures.capacity, None);
        assert_eq!(figures.service_clients.len(), 1);
    }

    #[tokio::test]
    async fn reads_the_company_data_only() {
        let kit = Kit::new();
        example(&kit);
        let other = Kit::new();

        let figures = capacity(&other).await;

        assert!(figures.accounts.is_empty());
        assert!(figures.third_party.is_empty());
        assert_eq!(figures.receivable, 0);
        assert_eq!(figures.capacity, Some(0));
    }
}

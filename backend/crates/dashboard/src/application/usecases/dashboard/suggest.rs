use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, UseCaseError, now};

use super::{StoredLayout, member, open_reader, read_version, unreadable, write};
use crate::application::evaluation::card_value::Failure;
use crate::application::evaluation::needs::{MAX_SOURCE_CALLS, most_source_calls};
use crate::application::evaluation::reader::SourceReader;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::ports::product_catalog::Product;
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;
use crate::enterprise::entities::card::{Card, Layout};
use crate::enterprise::entities::dashboard::Dashboard;
use crate::enterprise::value_objects::card_field::{CARDS, MAX_CARDS};
use crate::enterprise::value_objects::formula::{
    Formula, HarvestChoice, MetricLeaf, Params, QuantityUnit, StockOwner,
};
use crate::enterprise::value_objects::metric::Metric;
use crate::enterprise::value_objects::unit::Operator;

const MOST_CALLS_PER_PRODUCT: usize = 5;

pub struct SuggestDashboardRequest {
    pub version: i32,
    /// Whether the suggestions take the place of every stored card.
    pub replace: bool,
    pub company_kind: CompanyKind,
}

pub struct SuggestDashboardResponse {
    pub data: StoredLayout,
    pub truncated: bool,
}

pub struct SuggestDashboardUseCase {
    dashboard_repository: Arc<dyn DashboardRepository>,
    sources: Arc<dyn EvaluationSources>,
}

impl SuggestDashboardUseCase {
    pub fn new(
        dashboard_repository: Arc<dyn DashboardRepository>,
        sources: Arc<dyn EvaluationSources>,
    ) -> Self {
        Self {
            dashboard_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SuggestDashboardRequest,
    ) -> Result<SuggestDashboardResponse, UseCaseError> {
        let user_id = member(actor)?;
        let stored =
            read_version(&self.dashboard_repository, actor, user_id, request.version).await?;
        if !request.replace
            && stored
                .as_ref()
                .is_some_and(|stored| !stored.layout().is_empty())
        {
            return Err(UseCaseError::Conflict {
                code: "dashboard_not_empty",
                message: "O dashboard já tem cards. As sugestões são só para um dashboard vazio."
                    .to_string(),
            });
        }

        let mut suggestions = Suggestions {
            actor,
            kind: request.company_kind,
            products: HashMap::new(),
            cards: Vec::new(),
            truncated: false,
        };
        suggestions.add_company_figures()?;
        if PER_PRODUCT.iter().any(|metric| suggestions.offers(*metric)) {
            let mut reader = open_reader(&self.sources, actor, now()).await?;
            suggestions.add_per_product(&mut reader).await?;
        }
        suggestions.add_plain("Saldos negativos (quantidade)", Metric::NegativeCount)?;

        let truncated = suggestions.truncated;
        if suggestions.cards.is_empty() {
            return Ok(SuggestDashboardResponse {
                data: stored.as_ref().map(StoredLayout::from).unwrap_or_default(),
                truncated,
            });
        }
        let data = self
            .save(actor, user_id, stored.as_ref(), suggestions.cards)
            .await?;
        Ok(SuggestDashboardResponse { data, truncated })
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: uuid::Uuid,
        stored: Option<&Dashboard>,
        cards: Vec<Card>,
    ) -> Result<StoredLayout, UseCaseError> {
        write(
            &self.dashboard_repository,
            actor,
            user_id,
            stored,
            Layout::new(cards)?,
            "dashboard.dashboard.suggest",
        )
        .await
    }
}

const PER_PRODUCT: [Metric; 4] = [
    Metric::Stock,
    Metric::ContractsToReceive,
    Metric::ReceivingCapacity,
    Metric::AveragePurchasePrice,
];

struct Suggestions<'a> {
    actor: &'a Actor,
    kind: CompanyKind,
    products: HashMap<uuid::Uuid, Product>,
    cards: Vec<Card>,
    truncated: bool,
}

impl Suggestions<'_> {
    fn offers(&self, metric: Metric) -> bool {
        metric.offered_to(self.actor, self.kind)
    }

    fn add(&mut self, title: &str, formula: Formula) {
        if self.truncated {
            return;
        }
        let card = Card::suggested(title, formula);
        let calls = most_source_calls(self.cards.iter().chain([&card]), &self.products);
        if self.cards.len() >= MAX_CARDS || calls > MAX_SOURCE_CALLS {
            self.truncated = true;
            return;
        }
        self.cards.push(card);
    }

    fn add_plain(&mut self, title: &str, metric: Metric) -> Result<(), UseCaseError> {
        if self.offers(metric) {
            self.add(title, leaf(metric, Params::default())?);
        }
        Ok(())
    }

    fn add_company_figures(&mut self) -> Result<(), UseCaseError> {
        let figures = [
            ("Saldo das contas", Metric::AccountBalance),
            ("A receber em aberto", Metric::ReceivableOpen),
            ("A pagar em aberto", Metric::PayableOpen),
        ];
        for (title, metric) in figures {
            self.add_plain(title, metric)?;
        }
        if figures.iter().all(|(_, metric)| self.offers(*metric)) {
            let plain = |metric| leaf(metric, Params::default());
            let incoming = Formula::operation(
                Operator::Add,
                vec![
                    plain(Metric::AccountBalance)?,
                    plain(Metric::ReceivableOpen)?,
                ],
                CARDS,
            )?;
            let projected = Formula::operation(
                Operator::Subtract,
                vec![incoming, plain(Metric::PayableOpen)?],
                CARDS,
            )?;
            self.add("Caixa projetado", projected);
        }
        Ok(())
    }

    async fn add_per_product(&mut self, reader: &mut SourceReader) -> Result<(), UseCaseError> {
        let grains = reader.load_grain_products().await.map_err(unreadable)?;
        self.products = grains
            .iter()
            .map(|product| (product.id, product.clone()))
            .collect();
        for metric in PER_PRODUCT {
            if !self.offers(metric) {
                continue;
            }
            if metric.only_by_harvest() {
                for crop in grains.iter().filter_map(|product| product.crop.as_deref()) {
                    if reader.calls_left() < MOST_CALLS_PER_PRODUCT {
                        self.truncated = true;
                        return Ok(());
                    }
                    reader
                        .harvests_in_progress(crop)
                        .await
                        .map_err(unreadable)?;
                }
            }
            for product in &grains {
                if self.truncated || reader.calls_left() < MOST_CALLS_PER_PRODUCT {
                    self.truncated = true;
                    return Ok(());
                }
                self.add_for_product(reader, metric, product).await?;
            }
        }
        Ok(())
    }

    async fn add_for_product(
        &mut self,
        reader: &mut SourceReader,
        metric: Metric,
        product: &Product,
    ) -> Result<(), UseCaseError> {
        let name = &product.name;
        let current = Params {
            product_id: Some(product.id),
            harvest: Some(HarvestChoice::Current),
            ..Params::default()
        };
        let found = has_value(reader, metric, product)
            .await
            .map_err(unreadable)?;
        match metric {
            Metric::Stock if found.first => {
                let params = Params {
                    owner: Some(StockOwner::Company),
                    unit: Some(QuantityUnit::Sack),
                    ..current
                };
                self.add(&format!("Estoque · {name}"), leaf(metric, params)?);
            }
            Metric::ContractsToReceive => {
                if found.first {
                    self.add(
                        &format!("Contratos: a entregar · {name}"),
                        leaf(Metric::ContractsToDeliver, current)?,
                    );
                }
                if found.second {
                    self.add(
                        &format!("Contratos: a receber · {name}"),
                        leaf(metric, current)?,
                    );
                }
            }
            Metric::ReceivingCapacity if found.first => {
                let params = Params {
                    product_id: Some(product.id),
                    ..Params::default()
                };
                self.add(
                    &format!("Capacidade de recebimento · {name}"),
                    leaf(metric, params)?,
                );
            }
            Metric::AveragePurchasePrice if found.first => {
                self.add(
                    &format!("Preço médio de compra · {name}"),
                    leaf(metric, current)?,
                );
            }
            _ => {}
        }
        Ok(())
    }
}

fn leaf(metric: Metric, params: Params) -> Result<Formula, UseCaseError> {
    Ok(Formula::Metric(MetricLeaf::new(metric, params, CARDS)?))
}

#[derive(Default)]
struct Found {
    first: bool,
    second: bool,
}

async fn has_value(
    reader: &mut SourceReader,
    metric: Metric,
    product: &Product,
) -> Result<Found, Failure> {
    let mut found = Found::default();
    if metric == Metric::ReceivingCapacity {
        let capacity = reader.receiving_capacity().await?;
        found.first = capacity.per_product.contains_key(&product.id);
        return Ok(found);
    }
    let Some(crop) = product.crop.as_deref() else {
        return Ok(found);
    };
    for harvest in reader.harvests_in_progress(crop).await? {
        match metric {
            Metric::Stock => {
                let stock = reader.stock(Some(harvest.id), StockOwner::Company).await?;
                found.first |= stock.get(&product.id).is_some_and(|quantity| *quantity > 0);
            }
            Metric::ContractsToReceive => {
                let contracts = reader.open_contracts(harvest.id).await?;
                let open = contracts.get(&product.id).copied().unwrap_or_default();
                found.first |= open.to_deliver > 0;
                found.second |= open.to_receive > 0;
            }
            _ => {
                let positions = reader.positions(harvest.id).await?;
                found.first |= positions
                    .get(&product.id)
                    .is_some_and(|position| position.bought.priced_quantity > 0);
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
